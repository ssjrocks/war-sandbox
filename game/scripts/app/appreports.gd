# Shared crash and problem reporter for the ssjrocks Godot 4 apps (Godot 4.5 or later).
#
# Source of truth: ~/dev/app-reports/godot/appreports.gd (github.com/ssjrocks/app-reports).
# Copy it into an app unchanged with tools/add-to-godot-app.sh; don't edit the per-app copies.
#
# Same server and report format as android/AppReports.kt and python/appreports.py (schema 1).
# Add it as an autoload named AppReports, then at startup:
#   AppReports.init("io.github.ssjrocks.MyGame", "My Game", version, url, allowed)  # url "" = send nothing
#   AppReports.enabled = false                     # the player turned reports off later
#   AppReports.send_report(note, {"k": "v"}, func(ok: bool): ...)   # "Report a problem"
#   AppReports.report_error("feed", "parse failed")                 # caught error, once per run
#
# Crashes: Godot's crash handler writes the signal and backtrace to the log. If a run doesn't
# exit cleanly, the next start turns the previous log into a "crash" report (only when it holds
# a crash dump; a plain kill or power cut sends nothing). Engine errors (push_error, script
# errors, panics printed by GDExtensions) are captured with a Logger and sent as "error" reports,
# once per message per run, at most 10 per run. Reports queue as JSON in
# user://app-reports/pending and are posted gzipped; unsent ones retry on later starts
# (up to 20 kept, dropped after 7 days). The first start after install only records a baseline.
# The URL comes from the app's build, not this file (app repos may be public).
extends Node

const LIB_VERSION := 1
const MAX_TEXT := 512 * 1024
const MAX_PENDING := 20
const PENDING_MAX_AGE_S := 7 * 24 * 3600
const MAX_ERRORS_PER_RUN := 10
const DIR := "user://app-reports"
const CRASH_MARKERS := ["Program crashed with signal", "CrashHandlerException", "Program crashed"]

## Set false when the player turns reports off: nothing is queued or sent.
var enabled := true

var _cfg := {}
var _sent_errors := {}
var _http: HTTPRequest
var _queue_busy := false
var _waiting := {}  # pending file name -> Callable(ok: bool)
var _logger: Logger
var _in_handler := false


class _ErrorLogger extends Logger:
	var target: WeakRef

	func _log_error(function: String, file: String, line: int, code: String, rationale: String,
			_editor_notify: bool, error_type: int, script_backtraces: Array) -> void:
		if error_type == Logger.ERROR_TYPE_WARNING:
			return
		var bt := ""
		for b in script_backtraces:
			if b is ScriptBacktrace:
				bt += (b as ScriptBacktrace).format() + "\n"
		var t: Object = target.get_ref()
		if t:  # may be called from any thread
			t.call_deferred("_on_engine_error", function, file, line, code, rationale, bt)

	func _log_message(_message: String, _error: bool) -> void:
		pass


## Start reporting. app_id is a dotted id like io.github.ssjrocks.WarSandbox. With url "" (a local
## build) or report_enabled false (the player said no), nothing is queued or sent.
func init(app_id: String, app_name: String, version: String, url: String, report_enabled := true) -> void:
	enabled = report_enabled
	var first_start := not DirAccess.dir_exists_absolute(DIR)
	DirAccess.make_dir_recursive_absolute(DIR + "/pending")
	_cfg = {"app": app_id, "name": app_name, "version": version, "url": url,
		"started": Time.get_ticks_msec()}
	var marker := DIR + "/running"
	if FileAccess.file_exists(marker) and not first_start:
		_capture_previous_crash()
	var f := FileAccess.open(marker, FileAccess.WRITE)
	if f:
		f.store_string(str(OS.get_process_id()))
	_logger = _ErrorLogger.new()
	(_logger as _ErrorLogger).target = weakref(self)
	OS.add_logger(_logger)
	_http = HTTPRequest.new()
	_http.timeout = 30.0
	add_child(_http)
	_http.request_completed.connect(_on_request_completed)
	flush()


func _active() -> bool:
	return not _cfg.is_empty() and enabled and not String(_cfg["url"]).is_empty()


func _exit_tree() -> void:
	# A clean exit: the next start won't look for a crash dump.
	if not _cfg.is_empty():
		DirAccess.remove_absolute(DIR + "/running")
	if _logger:
		OS.remove_logger(_logger)


## "Report a problem": sends the recent log now. on_done(ok) runs on the main thread: true once the
## server has it, false if it's queued for a later start (or reports are off).
func send_report(note: String = "", extra: Dictionary = {}, on_done: Callable = Callable()) -> void:
	if not _active():
		if on_done.is_valid():
			on_done.call(false)
		return
	var r := _base("report")
	if not note.is_empty():
		r["note"] = note
	if not extra.is_empty():
		r["extra"] = extra
	var name := _save(r)
	if on_done.is_valid():
		_waiting[name] = on_done
	flush()


## A caught, non-fatal error. Repeats of the same tag and message go once per run.
func report_error(tag: String, message: String) -> void:
	_error_report(tag, message, "\tat %s(%s)" % [tag, _cfg.get("app", "?")])


func _on_engine_error(function: String, file: String, line: int, code: String, rationale: String, bt: String) -> void:
	if _in_handler:
		return
	_in_handler = true
	var msg := rationale if not rationale.is_empty() else code
	var stack := "%s\n\tat %s(%s:%d)\n%s" % [msg, function, file.get_file(), line, bt]
	_error_report("%s:%d" % [file.get_file(), line], msg, stack)
	_in_handler = false


func _error_report(key: String, message: String, stack: String) -> void:
	if not _active():
		return
	var k := key + "|" + message.left(200)
	if _sent_errors.size() >= MAX_ERRORS_PER_RUN or _sent_errors.has(k):
		return
	_sent_errors[k] = true
	var r := _base("error")
	r["exception"] = {"type": "GodotError", "message": message.left(2000), "stack": stack.right(MAX_TEXT)}
	_save(r)
	flush()


# --- crash from the previous run ----------------------------------------------------------------

func _capture_previous_crash() -> void:
	var log_path := _previous_log()
	if log_path.is_empty():
		return
	var text := _read_tail(log_path)
	var dump := parse_crash_dump(text)
	if dump.is_empty() or not _active():
		return
	var r := _base("crash")
	r["exception"] = dump
	r["log"] = text
	r["happenedAt"] = _iso(FileAccess.get_modified_time(log_path))
	_save(r)


## The newest rotated log: Godot renames the last run's godot.log when this run starts.
func _previous_log() -> String:
	var dir := DirAccess.open("user://logs")
	if dir == null:
		return ""
	var best := ""
	var best_time := 0
	for f in dir.get_files():
		if f.begins_with("godot") and f.ends_with(".log") and f != "godot.log":
			var t := FileAccess.get_modified_time("user://logs/" + f)
			if t > best_time:
				best_time = t
				best = "user://logs/" + f
	return best


## Turns Godot's crash-handler output into {"type", "message", "stack"}; {} if there is none.
## Stack lines get "\tat function(module)" so the server groups repeats of the same crash.
static func parse_crash_dump(text: String) -> Dictionary:
	var start := -1
	for m in CRASH_MARKERS:
		start = text.rfind(m)
		if start >= 0:
			break
	if start < 0:
		return {}
	var tail := text.substr(start)
	var lines := tail.split("\n")
	var message := lines[0].strip_edges()
	var frames := PackedStringArray()
	for l in lines:
		var s := l.strip_edges()
		if s.begins_with("-- END OF") or s.begins_with("-- END"):
			break
		if s.begins_with("[") and s.contains("]"):
			var body := s.substr(s.find("]") + 1).strip_edges()
			frames.append("\tat " + _frame_name(body))
	var signal_name := message.get_slice("signal", 1).strip_edges() if message.contains("signal") else ""
	return {
		"type": "NativeCrash" + (" (signal %s)" % signal_name if not signal_name.is_empty() else ""),
		"message": message,
		"stack": (tail.left(MAX_TEXT) + "\n" + "\n".join(frames)).right(MAX_TEXT),
	}


## One backtrace frame -> "func(module)", or "+offset(module)" when there's no symbol (the offset
## is stable within one build, unlike the address), so the server can group repeats.
## Godot 4.7: "7a51.. (libfoo.so+8e90fb) - std::rethrow_exception(...)" or "... - /path/libfoo.so(+0x8e90fb) [0x7a51..]".
## Older: "/path/libfoo.so(func+0x12) [0x7f..] (file.cpp:42)".
static func _frame_name(body: String) -> String:
	var m := RegEx.create_from_string("^[0-9a-fA-Fx]+ \\(([^)]+)\\+([0-9a-fA-Fx]+)\\)(?: - (.*))?$").search(body)
	if m:
		var mod := m.get_string(1)
		var sym := m.get_string(3).strip_edges()
		if sym.is_empty() or sym.contains(" [0x") or sym.begins_with("/"):
			return "+%s(%s)" % [m.get_string(2), mod]
		return "%s(%s)" % [sym.get_slice("(", 0).strip_edges(), mod]
	var module := body.get_slice("(", 0).strip_edges().get_file()
	var inside := body.get_slice("(", 1).get_slice(")", 0)
	var fn := inside.get_slice("+", 0)
	if fn.is_empty() or fn.begins_with("0x"):
		fn = "?"
	if module.is_empty():
		module = "?"
	return "%s(%s)" % [fn, module]


# --- report building -----------------------------------------------------------------------------

func _base(kind: String) -> Dictionary:
	var vi := Engine.get_version_info()
	var r := {
		"schema": 1,
		"lib": LIB_VERSION,
		"app": _cfg["app"],
		"appName": _cfg["name"],
		"version": _cfg["version"],
		"versionCode": null,
		"debuggable": OS.is_debug_build(),
		"kind": kind,
		"happenedAt": _iso(Time.get_unix_time_from_system()),
		"installId": _install_id(),
		"process": "godot %d" % OS.get_process_id(),
		"uptimeSec": int((Time.get_ticks_msec() - int(_cfg["started"])) / 1000),
		"thread": "main",
		"device": {
			"manufacturer": _dmi("sys_vendor", "PC"),
			"model": _dmi("product_name", OS.get_model_name()),
			"os": "%s %s" % [OS.get_distribution_name(), OS.get_version()],
			"kernel": _sys_line("/proc/sys/kernel/osrelease", OS.get_version()),
			"godot": String(vi.get("string", "")),
			"arch": Engine.get_architecture_name(),
			"cpu": OS.get_processor_name(),
			"gpu": RenderingServer.get_video_adapter_name(),
			"gpuDriver": " ".join(OS.get_video_adapter_driver_info()),
		},
	}
	if kind != "crash":
		var current := _read_tail("user://logs/godot.log")
		if not current.is_empty():
			r["log"] = current
	return r


static func _dmi(name: String, fallback: String) -> String:
	return _sys_line("/sys/class/dmi/id/" + name, fallback)


## First line of a /sys or /proc file (Linux). These report a size they don't deliver, so
## get_as_text() fails on them; get_line() doesn't.
static func _sys_line(path: String, fallback: String) -> String:
	if OS.get_name() != "Linux":
		return fallback
	var f := FileAccess.open(path, FileAccess.READ)
	if f == null:
		return fallback
	var v := f.get_line().strip_edges()
	return v if not v.is_empty() else fallback


static func _read_tail(path: String) -> String:
	var f := FileAccess.open(path, FileAccess.READ)
	if f == null:
		return ""
	var size := f.get_length()
	if size > MAX_TEXT:
		f.seek(size - MAX_TEXT)
	return f.get_buffer(mini(size, MAX_TEXT)).get_string_from_utf8()


func _install_id() -> String:
	var p := DIR + "/install-id"
	if FileAccess.file_exists(p):
		return FileAccess.get_file_as_string(p).strip_edges()
	var id := Crypto.new().generate_random_bytes(16).hex_encode()
	var f := FileAccess.open(p, FileAccess.WRITE)
	if f:
		f.store_string(id)
	return id


static func _iso(unix: float) -> String:
	var ms := int(fmod(unix, 1.0) * 1000.0)
	return "%s.%03dZ" % [Time.get_datetime_string_from_unix_time(int(unix), false), ms]


# --- queue and upload ----------------------------------------------------------------------------

func _save(report: Dictionary) -> String:
	var name := "%d-%s-%s.json" % [int(Time.get_unix_time_from_system() * 1000), report["kind"],
		Crypto.new().generate_random_bytes(4).hex_encode()]
	var f := FileAccess.open(DIR + "/pending/" + name, FileAccess.WRITE)
	if f:
		f.store_string(JSON.stringify(report))
		f.close()
	var files := _pending_files()
	while files.size() > MAX_PENDING:
		DirAccess.remove_absolute(DIR + "/pending/" + files[0])
		files.remove_at(0)
	return name


func _pending_files() -> PackedStringArray:
	var out := PackedStringArray()
	var d := DirAccess.open(DIR + "/pending")
	if d:
		for f in d.get_files():
			if f.ends_with(".json"):
				out.append(f)
	out.sort()
	return out


## Sends queued reports oldest first; stops at the first network or server failure.
func flush() -> void:
	if _queue_busy or _cfg.is_empty() or String(_cfg["url"]).is_empty() or _http == null:
		return
	for f in _pending_files():
		var age := Time.get_unix_time_from_system() - f.get_slice("-", 0).to_int() / 1000.0
		if age > PENDING_MAX_AGE_S:
			DirAccess.remove_absolute(DIR + "/pending/" + f)
			continue
		var body := FileAccess.get_file_as_bytes(DIR + "/pending/" + f).compress(FileAccess.COMPRESSION_GZIP)
		var headers := ["Content-Type: application/json", "Content-Encoding: gzip",
			"User-Agent: AppReports/%d %s" % [LIB_VERSION, _cfg["app"]]]
		_http.set_meta("file", f)
		if _http.request_raw(String(_cfg["url"]), headers, HTTPClient.METHOD_POST, body) == OK:
			_queue_busy = true
		return


func _on_request_completed(result: int, code: int, _headers: PackedStringArray, _body: PackedByteArray) -> void:
	_queue_busy = false
	var f: String = _http.get_meta("file", "")
	var done := result == HTTPRequest.RESULT_SUCCESS and code >= 200 and code < 300
	var retry := result != HTTPRequest.RESULT_SUCCESS or code in [408, 429] or code >= 500
	if not retry:  # sent, or rejected for good
		DirAccess.remove_absolute(DIR + "/pending/" + f)
	if _waiting.has(f):
		var cb: Callable = _waiting[f]
		_waiting.erase(f)
		cb.call(done)
	if not retry:
		flush()
