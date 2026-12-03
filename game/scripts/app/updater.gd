# SPDX-License-Identifier: AGPL-3.0-or-later
class_name Updater
extends Node
## Click-to-update. Downloads this platform's archive from a release, checks it against the release's
## SHA256SUMS.txt, checks that file's ECDSA signature against the public key built into the game,
## then swaps the files in the install folder (keeping the old ones until it worked) and lets the
## caller restart. Anything unsigned, altered or incomplete is refused and the old files stay.
##
## Releases are signed in CI (tools/package_release.sh) with a key held only in the repo's secrets
## and the maintainer's machine.

signal progress(stage: String, done: int, total: int)
signal finished(ok: bool, message: String)

const PUBLIC_KEY := """-----BEGIN PUBLIC KEY-----
MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE+h3GqPmApd7LXjqlzXyhj/77r885
1H5KJHGtINXA3zMVhXc8r15h2c0IPY8gLHCy1TMDjLZkPrW5p20nDahQSA==
-----END PUBLIC KEY-----"""
const SUMS := "SHA256SUMS.txt"
const SIG := "SHA256SUMS.txt.sig"
const OLD_SUFFIX := ".old-update"
const STAGING := ".update-staging"
const WORK_DIR := "user://updates"

var _http: HTTPRequest
var _busy := false


## The release archive name for this platform, e.g. "-linux-x86_64.tar.gz".
static func asset_suffix() -> String:
	return "-windows-x86_64.zip" if OS.get_name() == "Windows" else "-linux-x86_64.tar.gz"


static func install_dir() -> String:
	return OS.get_executable_path().get_base_dir()


## True for exported builds in a folder we can write to; otherwise offer the download page instead.
static func can_update() -> bool:
	if not OS.has_feature("template") or OS.has_feature("editor"):
		return false
	if not OS.get_name() in ["Linux", "Windows"]:
		return false
	var probe := install_dir().path_join(".war-sandbox-write-test")
	var f := FileAccess.open(probe, FileAccess.WRITE)
	if f == null:
		return false
	f.close()
	DirAccess.remove_absolute(probe)
	return true


## Deletes what the last update left behind (Windows can't delete files that were running).
static func cleanup_previous() -> void:
	if not OS.has_feature("template"):
		return
	var dir := install_dir()
	for f in DirAccess.get_files_at(dir):
		if f.ends_with(OLD_SUFFIX):
			DirAccess.remove_absolute(dir.path_join(f))
	_remove_tree(dir.path_join(STAGING))


## Downloads, verifies and installs the release described by UpdateCheck's result.
func install(release: Dictionary) -> void:
	if _busy:
		return
	_busy = true
	# Yield first, so even an immediate failure arrives after the caller has started awaiting `finished`.
	await get_tree().process_frame
	var urls := {}
	for a in release.get("assets", []):
		urls[a["name"]] = a["url"]
	var archive := ""
	for name in urls:
		if String(name).ends_with(asset_suffix()):
			archive = name
	if archive.is_empty() or not urls.has(SUMS) or not urls.has(SIG):
		_fail("this release has no signed %s build" % asset_suffix().trim_prefix("-"))
		return

	DirAccess.make_dir_recursive_absolute(WORK_DIR)
	progress.emit("Checking the release signature", 0, 0)
	if await _download(urls[SUMS], WORK_DIR.path_join(SUMS), 0) != OK \
			or await _download(urls[SIG], WORK_DIR.path_join(SIG), 0) != OK:
		_fail("couldn't download the release checksums")
		return
	var sums := FileAccess.get_file_as_bytes(WORK_DIR.path_join(SUMS))
	if not signature_ok(sums, FileAccess.get_file_as_bytes(WORK_DIR.path_join(SIG))):
		_fail("the release signature doesn't match; nothing was installed")
		return
	var expected := expected_sha256(sums.get_string_from_utf8(), archive)
	if expected.is_empty():
		_fail("%s isn't listed in the signed checksums" % archive)
		return

	var local := WORK_DIR.path_join(archive)
	if await _download(urls[archive], local, int(_size_of(release, archive))) != OK:
		_fail("the download failed")
		return
	progress.emit("Verifying the download", 0, 0)
	if FileAccess.get_sha256(local) != expected:
		_fail("the download is damaged or altered (checksum mismatch); nothing was installed")
		return

	progress.emit("Installing", 0, 0)
	var staging := install_dir().path_join(STAGING)
	_remove_tree(staging)
	DirAccess.make_dir_recursive_absolute(staging)
	var err := _extract(ProjectSettings.globalize_path(local), staging)
	if not err.is_empty():
		_remove_tree(staging)
		_fail("couldn't unpack the update: " + err)
		return
	err = _swap_in(staging, install_dir())
	_remove_tree(staging)
	DirAccess.remove_absolute(local)
	if not err.is_empty():
		_fail(err)
		return
	_busy = false
	finished.emit(true, "Updated to %s." % release.get("latest", "?"))


## Starts the (new) game executable with the same engine and game arguments, minus `drop`, and quits
## this one. (get_cmdline_args() leaves out the game's own arguments after "--", so add them back.)
func restart(drop: PackedStringArray = []) -> void:
	var args := PackedStringArray()
	for a in OS.get_cmdline_args():
		if not a in drop:
			args.append(a)
	var user := PackedStringArray()
	for a in OS.get_cmdline_user_args():
		if not a in drop:
			user.append(a)
	if not user.is_empty():
		args.append("--")
		args.append_array(user)
	# After the swap the running file has been renamed *.old-update, and the OS may report that
	# name; launch the newly installed executable under the original name instead.
	var exe := OS.get_executable_path().trim_suffix(OLD_SUFFIX)
	var pid := OS.create_process(exe, args)
	print("Restarting: pid %d, %s %s" % [pid, exe, " ".join(args)])
	get_tree().quit(0)


static func signature_ok(data: PackedByteArray, signature: PackedByteArray) -> bool:
	var key := CryptoKey.new()
	if key.load_from_string(PUBLIC_KEY, true) != OK or signature.is_empty():
		return false
	var h := HashingContext.new()
	h.start(HashingContext.HASH_SHA256)
	h.update(data)
	return Crypto.new().verify(HashingContext.HASH_SHA256, h.finish(), signature, key)


## The hex SHA-256 listed for `file_name` in a sha256sum-style file, or "".
static func expected_sha256(sums: String, file_name: String) -> String:
	for line in sums.split("\n", false):
		var parts := line.strip_edges().split(" ", false)
		if parts.size() == 2 and parts[1].trim_prefix("*") == file_name and parts[0].length() == 64:
			return parts[0].to_lower()
	return ""


func _size_of(release: Dictionary, name: String) -> int:
	for a in release.get("assets", []):
		if a["name"] == name:
			return int(a.get("size", 0))
	return 0


var _result: Array = []


## Downloads `url` to `path`, reporting progress against `expected_size` (0 = don't report).
func _download(url: String, path: String, expected_size: int) -> Error:
	if _http == null:
		_http = HTTPRequest.new()
		_http.timeout = 600.0
		_http.max_redirects = 10
		add_child(_http)
		_http.request_completed.connect(func(result: int, code: int, _h: PackedStringArray, _b: PackedByteArray) -> void:
			_result = [result, code])
	_result = []
	_http.download_file = path
	if _http.request(url) != OK:
		return FAILED
	while _result.is_empty():
		if expected_size > 0:
			progress.emit("Downloading", _http.get_downloaded_bytes(), expected_size)
		await get_tree().create_timer(0.2).timeout
	return OK if _result[0] == HTTPRequest.RESULT_SUCCESS and _result[1] == 200 else FAILED


## Unpacks the archive into `dest`, dropping its single top-level folder.
static func _extract(archive: String, dest: String) -> String:
	if archive.ends_with(".tar.gz"):
		var out := []
		var code := OS.execute("tar", ["-xzf", archive, "-C", dest, "--strip-components=1"], out, true)
		return "" if code == 0 else "tar exit %d: %s" % [code, "".join(out).left(300)]
	var zip := ZIPReader.new()
	if zip.open(archive) != OK:
		return "not a zip file"
	for path in zip.get_files():
		var rel := path.substr(path.find("/") + 1) if path.contains("/") else path
		if rel.is_empty() or rel.ends_with("/") or rel.contains(".."):
			continue
		var target := dest.path_join(rel)
		DirAccess.make_dir_recursive_absolute(target.get_base_dir())
		var f := FileAccess.open(target, FileAccess.WRITE)
		if f == null:
			zip.close()
			return "can't write " + rel
		f.store_buffer(zip.read_file(path))
		f.close()
	zip.close()
	return ""


## Moves every file from `staging` into `install`, renaming files it replaces to *.old-update first
## (Windows can rename running files but not overwrite them). Rolls back if any step fails.
static func _swap_in(staging: String, install: String) -> String:
	var files := _list_files(staging, "")
	if files.is_empty():
		return "the update was empty"
	var done: Array[PackedStringArray] = []  # [target, backup or ""]
	for rel in files:
		var target := install.path_join(rel)
		var backup := ""
		DirAccess.make_dir_recursive_absolute(target.get_base_dir())
		if FileAccess.file_exists(target):
			backup = target + OLD_SUFFIX
			if FileAccess.file_exists(backup):
				DirAccess.remove_absolute(backup)
			if DirAccess.rename_absolute(target, backup) != OK:
				_roll_back(done)
				return "couldn't move aside " + rel
		if DirAccess.rename_absolute(staging.path_join(rel), target) != OK:
			if not backup.is_empty():
				DirAccess.rename_absolute(backup, target)
			_roll_back(done)
			return "couldn't install " + rel
		done.append(PackedStringArray([target, backup]))
	return ""


static func _roll_back(done: Array[PackedStringArray]) -> void:
	for i in range(done.size() - 1, -1, -1):
		DirAccess.remove_absolute(done[i][0])
		if not done[i][1].is_empty():
			DirAccess.rename_absolute(done[i][1], done[i][0])


static func _list_files(root: String, rel: String) -> PackedStringArray:
	var out := PackedStringArray()
	var here := root.path_join(rel)
	for f in DirAccess.get_files_at(here):
		out.append(rel.path_join(f) if not rel.is_empty() else f)
	for d in DirAccess.get_directories_at(here):
		out.append_array(_list_files(root, rel.path_join(d) if not rel.is_empty() else d))
	return out


static func _remove_tree(path: String) -> void:
	if not DirAccess.dir_exists_absolute(path):
		return
	for d in DirAccess.get_directories_at(path):
		_remove_tree(path.path_join(d))
	for f in DirAccess.get_files_at(path):
		DirAccess.remove_absolute(path.path_join(f))
	DirAccess.remove_absolute(path)


func _fail(message: String) -> void:
	_busy = false
	finished.emit(false, message)
