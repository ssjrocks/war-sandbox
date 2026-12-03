# SPDX-License-Identifier: AGPL-3.0-or-later
extends Node
## Start-up services (autoload "App"): build info, player settings, error reports (AppReports),
## update check, and their dialogs: first-start notice, "Report a problem", "Update available".
##
## Test flags (after `--`):
##   --no-reports           never send (tests and CI use this; --smoke-test implies it)
##   --check-update         print "UPDATE status=..." and quit
##   --report-test=NOTE     send a problem report, print "REPORT sent=true|false" and quit
##   --crash-test           crash on purpose via Godot's crash handler (to test crash reports)
##   --reports-url=URL      debug builds only: override the report URL

const APP_ID := "io.github.ssjrocks.WarSandbox"
const APP_NAME := "War Sandbox"
const SETTINGS_PATH := "user://settings.cfg"
const BUILD_INFO := "res://build_info.cfg"

var version := ""
var commit := ""
var reports_url := ""
var settings := ConfigFile.new()
var args := {}

var _ui: CanvasLayer
var _toast: Label


func _ready() -> void:
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=", true, 1)
		args[kv[0]] = kv[1] if kv.size() > 1 else ""
	_load_build_info()
	settings.load(SETTINGS_PATH)

	var no_reports := args.has("no-reports") or args.has("smoke-test")
	AppReports.init(APP_ID, APP_NAME, version, "" if no_reports else reports_url,
		bool(settings.get_value("reports", "enabled", true)) and not no_reports)

	if args.has("check-update"):
		_cli_check_update()
		return
	if args.has("report-test"):
		_cli_report_test()
		return
	if args.has("crash-test"):
		OS.crash("War Sandbox crash test (--crash-test)")
		return
	if DisplayServer.get_name() == "headless" or args.has("smoke-test"):
		return

	_build_ui()
	if not settings.get_value("reports", "notice_shown", false):
		_show_reports_notice()
	if settings.get_value("updates", "check", true) and not version.contains("-dev"):
		var uc := UpdateCheck.new()
		add_child(uc)
		uc.finished.connect(_on_update_result)
		uc.check(version)


func _load_build_info() -> void:
	version = String(ProjectSettings.get_setting("application/config/version", "0.0.0")) + "-dev"
	var bi := ConfigFile.new()
	if bi.load(BUILD_INFO) == OK:  # written by CI before export
		version = String(bi.get_value("build", "version", version))
		commit = String(bi.get_value("build", "commit", ""))
		reports_url = String(bi.get_value("build", "reports_url", ""))
	if OS.is_debug_build() and args.has("reports-url"):
		reports_url = String(args["reports-url"])


func save_setting(section: String, key: String, value: Variant) -> void:
	settings.set_value(section, key, value)
	settings.save(SETTINGS_PATH)


# --- command-line checks --------------------------------------------------------------------------

func _cli_check_update() -> void:
	var uc := UpdateCheck.new()
	add_child(uc)
	uc.finished.connect(func(r: Dictionary) -> void:
		print("UPDATE status=%s latest=%s current=%s error=%s" % [
			r.get("status"), r.get("latest", "-"), version, r.get("error", "-")])
		get_tree().quit(0 if r.get("status") != "error" else 1))
	uc.check(String(args.get("check-update")) if not String(args["check-update"]).is_empty() else version)


func _cli_report_test() -> void:
	var note := "Test report: " + String(args["report-test"])
	AppReports.send_report(note, {"test": true}, func(ok: bool) -> void:
		print("REPORT sent=%s url_set=%s" % [ok, not reports_url.is_empty()])
		get_tree().quit(0 if ok else 1))
	if reports_url.is_empty() or not AppReports.enabled:
		print("REPORT sent=false url_set=%s enabled=%s" % [not reports_url.is_empty(), AppReports.enabled])
		get_tree().quit(1)


# --- dialogs --------------------------------------------------------------------------------------

func _build_ui() -> void:
	_ui = CanvasLayer.new()
	_ui.layer = 50
	add_child(_ui)
	var bar := HBoxContainer.new()
	bar.set_anchors_and_offsets_preset(Control.PRESET_TOP_RIGHT)
	bar.position = Vector2(-220, 8)
	bar.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	var report := Button.new()
	report.text = "Report a problem"
	report.pressed.connect(_show_report_dialog)
	bar.add_child(report)
	_ui.add_child(bar)
	_toast = Label.new()
	_toast.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_LEFT)
	_toast.position = Vector2(12, -40)
	_toast.add_theme_color_override("font_outline_color", Color.BLACK)
	_toast.add_theme_constant_override("outline_size", 4)
	_ui.add_child(_toast)


func _toast_text(text: String) -> void:
	_toast.text = text
	get_tree().create_timer(6.0).timeout.connect(func() -> void:
		if _toast.text == text:
			_toast.text = "")


func _show_reports_notice() -> void:
	var d := AcceptDialog.new()
	d.title = "Crash and error reports"
	d.dialog_text = ("If War Sandbox crashes or hits an error, it sends a report to its developer:\n"
		+ "the game version, your OS, CPU and GPU, the error or crash trace and the game's own log.\n"
		+ "No files or personal data. You can turn this off now, or later in settings.cfg (see the README).")
	d.ok_button_text = "OK"
	d.add_button("Turn off reports", true, "off")
	d.custom_action.connect(func(action: StringName) -> void:
		if action == &"off":
			AppReports.enabled = false
			save_setting("reports", "enabled", false)
			_toast_text("Error reports are off.")
		d.hide())
	d.visibility_changed.connect(func() -> void:
		if not d.visible:
			save_setting("reports", "notice_shown", true)
			d.queue_free())
	_ui.add_child(d)
	d.popup_centered()


func _show_report_dialog() -> void:
	var d := ConfirmationDialog.new()
	d.title = "Report a problem"
	d.ok_button_text = "Send"
	var box := VBoxContainer.new()
	var info := Label.new()
	info.text = "What went wrong? The report includes the game's log and your PC's OS/GPU."
	box.add_child(info)
	var text := TextEdit.new()
	text.custom_minimum_size = Vector2(460, 140)
	box.add_child(text)
	d.add_child(box)
	d.confirmed.connect(func() -> void:
		if not AppReports.enabled:
			_toast_text("Reports are turned off in the settings.")
			return
		AppReports.send_report(text.text, {}, func(ok: bool) -> void:
			_toast_text("Report sent. Thank you!" if ok else "Couldn't send now; it will go next time.")))
	d.visibility_changed.connect(func() -> void:
		if not d.visible:
			d.queue_free())
	_ui.add_child(d)
	d.popup_centered()


func _on_update_result(r: Dictionary) -> void:
	if r.get("status") != "update":
		return
	var d := ConfirmationDialog.new()
	d.title = "Update available"
	d.dialog_text = "War Sandbox %s is available (you have %s)." % [r["latest"], version]
	d.ok_button_text = "Open download page"
	d.cancel_button_text = "Later"
	d.confirmed.connect(func() -> void: OS.shell_open(String(r["url"])))
	_ui.add_child(d)
	d.popup_centered()
