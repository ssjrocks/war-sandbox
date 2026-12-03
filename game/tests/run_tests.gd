# SPDX-License-Identifier: AGPL-3.0-or-later
extends SceneTree
## GDScript unit tests, no add-ons needed:  godot --headless --path game --script res://tests/run_tests.gd
## Prints one line per failure and "TESTS OK n" / "TESTS FAILED"; exit code 0 / 1.

const AppReportsScript := preload("res://scripts/app/appreports.gd")

var _failures := 0
var _count := 0


func _initialize() -> void:
	_test_version_compare()
	_test_crash_dump_linux()
	_test_crash_dump_windows()
	_test_no_crash_dump()
	_test_crash_dump_godot47()
	_test_update_signature()
	_test_expected_sha256()
	print("TESTS OK %d" % _count if _failures == 0 else "TESTS FAILED %d of %d" % [_failures, _count])
	quit(0 if _failures == 0 else 1)


func _check(cond: bool, what: String) -> void:
	_count += 1
	if not cond:
		_failures += 1
		printerr("FAIL: " + what)


func _test_version_compare() -> void:
	_check(UpdateCheck.is_newer("0.0.2", "0.0.1"), "0.0.2 > 0.0.1")
	_check(UpdateCheck.is_newer("v0.1.0", "0.0.9"), "v0.1.0 > 0.0.9")
	_check(UpdateCheck.is_newer("1.0.0", "0.10.0"), "1.0.0 > 0.10.0")
	_check(not UpdateCheck.is_newer("0.0.1", "0.0.1"), "equal is not newer")
	_check(not UpdateCheck.is_newer("0.0.1", "0.0.2"), "older is not newer")
	_check(UpdateCheck.is_newer("0.1.0", "0.1.0-dev.abc1234"), "release beats its own dev build")
	_check(not UpdateCheck.is_newer("0.1.0-dev.x", "0.1.0"), "dev build doesn't beat release")
	_check(UpdateCheck.is_newer("0.0.10", "0.0.9"), "numeric, not string, compare")


func _test_crash_dump_linux() -> void:
	var log_text := """Godot Engine v4.7.2.stable.official - https://godotengine.org
some line
================================================================
handle_crash: Program crashed with signal 11
Engine version: Godot Engine v4.7.2.stable.official (ed1daf0bf)
Dumping the backtrace. Please include this when reporting the bug to the project developer.
[1] /lib/x86_64-linux-gnu/libc.so.6(+0x45330) [0x7f00000045330] (??:0)
[2] /home/u/war-sandbox/libwarsim_gdext.linux.release.x86_64.so(warsim_step+0x1f) [0x7f1] (??:0)
[3] ./war-sandbox.x86_64() [0x4a5b] (??:0)
-- END OF C++ BACKTRACE --
================================================================
"""
	var d: Dictionary = AppReportsScript.parse_crash_dump(log_text)
	_check(not d.is_empty(), "linux dump found")
	_check(String(d.get("type", "")).begins_with("NativeCrash (signal 11"), "signal in type: %s" % d.get("type"))
	var stack := String(d.get("stack", ""))
	_check(stack.contains("\tat warsim_step(libwarsim_gdext.linux.release.x86_64.so)"), "named frame")
	_check(stack.contains("\tat ?(libc.so.6)"), "unnamed frame keeps module")


func _test_crash_dump_windows() -> void:
	var log_text := """CrashHandlerException: Program crashed
Engine version: Godot Engine v4.7.2.stable.official (ed1daf0bf)
Dumping the backtrace. Please include this when reporting the bug to the project developer.
[0] warsim_gdext.windows.release.x86_64.dll(foo+0x10)
[1] war-sandbox.exe
-- END OF C++ BACKTRACE --
"""
	var d: Dictionary = AppReportsScript.parse_crash_dump(log_text)
	_check(not d.is_empty(), "windows dump found")
	_check(String(d.get("stack", "")).contains("\tat foo(warsim_gdext.windows.release.x86_64.dll)"), "windows frame")


## Pins the key built into the updater to the real signing key: this signature was made with the
## private key (kept outside the repo) over the text below. If it stops verifying, the embedded
## public key no longer matches and no release could be installed.
func _test_update_signature() -> void:
	var data := "war-sandbox update key check\n".to_utf8_buffer()
	var sig := Marshalls.base64_to_raw("MEYCIQDSipgK7HVIMFaJowmmg6/4RmwHE4mS+KFaKozOEs8CGwIhAOXp6ElBOzTRh4JbZsp0omIt40F06yCD5n4JTiyxknlC")
	_check(Updater.signature_ok(data, sig), "embedded public key matches the signing key")
	var tampered := data.duplicate()
	tampered[0] = tampered[0] ^ 1
	_check(not Updater.signature_ok(tampered, sig), "tampered data is rejected")
	_check(not Updater.signature_ok(data, PackedByteArray()), "missing signature is rejected")


func _test_expected_sha256() -> void:
	var sums := "%s  war-sandbox-0.0.3-linux-x86_64.tar.gz\n%s  war-sandbox-0.0.3-windows-x86_64.zip\n" % ["a".repeat(64), "B".repeat(64)]
	_check(Updater.expected_sha256(sums, "war-sandbox-0.0.3-linux-x86_64.tar.gz") == "a".repeat(64), "sums lookup")
	_check(Updater.expected_sha256(sums, "war-sandbox-0.0.3-windows-x86_64.zip") == "b".repeat(64), "sums lowercased")
	_check(Updater.expected_sha256(sums, "other.zip").is_empty(), "unknown file has no sum")


## Lines from a real Godot 4.7.2 crash dump (Spike A, 2026-12-03).
func _test_crash_dump_godot47() -> void:
	var log_text := """================================================================
handle_crash: Program crashed with signal 11
Engine version: Godot Engine v4.7.2.stable.official (ed1daf0bf001b61586d9930840f2f1394092c079)
Dumping the backtrace. Please include this when reporting the bug on: https://github.com/godotengine/godot/issues
Load address: 400000

[1] 7a517bc45cb0 (libc.so.6+45cb0) - /usr/lib/x86_64-linux-gnu/libc.so.6(+0x45cb0) [0x7a517bc45cb0]
[2] 7a51704c357e (libstdc++.so.6+c357e) - std::rethrow_exception(std::__exception_ptr::exception_ptr)
[3] 7a510eee90fb (libGodot3DTiles.linux.template_release.x86_64.so+8e90fb) - /x/bin/libGodot3DTiles.linux.template_release.x86_64.so(+0x8e90fb) [0x7a510eee90fb
[28] 42c157 (main+2c157) - godot() [0x42c157]
-- END OF C++ BACKTRACE --
"""
	var d: Dictionary = AppReportsScript.parse_crash_dump(log_text)
	var stack := String(d.get("stack", ""))
	_check(stack.contains("\tat +45cb0(libc.so.6)"), "path-only frame keeps module offset")
	_check(stack.contains("\tat std::rethrow_exception(libstdc++.so.6)"), "symbol frame")
	_check(stack.contains("\tat +8e90fb(libGodot3DTiles.linux.template_release.x86_64.so)"), "truncated path frame")
	_check(stack.contains("\tat +2c157(main)"), "main executable frame")
	_check(not stack.contains("7a517bc45cb0("), "no raw addresses as names")


func _test_no_crash_dump() -> void:
	_check(AppReportsScript.parse_crash_dump("normal log\nERROR: something\n").is_empty(), "no dump in normal log")
