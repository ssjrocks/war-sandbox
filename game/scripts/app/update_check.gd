# SPDX-License-Identifier: AGPL-3.0-or-later
class_name UpdateCheck
extends Node
## Asks GitHub for the latest War Sandbox release and reports whether it is newer than this build.
## Sends nothing but a plain HTTPS GET (GitHub sees the IP address, as with any web request).

signal finished(result: Dictionary)
## result: {"status": "update"|"current"|"none"|"error", "latest": "0.1.0", "url": "...", "notes": "...",
##          "assets": [{"name", "url", "size"}], "error": "..."}

const API_URL := "https://api.github.com/repos/ssjrocks/war-sandbox/releases/latest"

var _http: HTTPRequest


## Starts the check; `current` is this build's version ("0.0.1" or "0.0.1-dev.abc1234").
## `feed` replaces the GitHub API URL (tests); updates are still only installed if signed.
func check(current: String, feed: String = "") -> void:
	_http = HTTPRequest.new()
	_http.timeout = 15.0
	add_child(_http)
	_http.request_completed.connect(_on_done.bind(current))
	var headers := ["Accept: application/vnd.github+json", "User-Agent: war-sandbox/" + current]
	var err := _http.request(feed if not feed.is_empty() else API_URL, headers)
	if err != OK:
		finished.emit({"status": "error", "error": "request failed to start (%d)" % err})


func _on_done(result: int, code: int, _headers: PackedStringArray, body: PackedByteArray, current: String) -> void:
	_http.queue_free()
	if result != HTTPRequest.RESULT_SUCCESS:
		finished.emit({"status": "error", "error": "network error %d" % result})
		return
	if code == 404:
		finished.emit({"status": "none"})  # no releases published yet
		return
	if code != 200:
		finished.emit({"status": "error", "error": "HTTP %d" % code})
		return
	var data: Variant = JSON.parse_string(body.get_string_from_utf8())
	if not data is Dictionary or not data.has("tag_name"):
		finished.emit({"status": "error", "error": "unexpected reply"})
		return
	var latest := String(data["tag_name"]).trim_prefix("v")
	var assets: Array[Dictionary] = []
	for a in data.get("assets", []):
		if a is Dictionary and a.has("name") and a.has("browser_download_url"):
			assets.append({"name": String(a["name"]), "url": String(a["browser_download_url"]),
				"size": int(a.get("size", 0))})
	finished.emit({
		"status": "update" if is_newer(latest, current) else "current",
		"latest": latest, "url": String(data.get("html_url", "")), "notes": String(data.get("body", "")),
		"assets": assets,
	})


## True if `candidate` is a later release than `current`. A dev build ("0.1.0-dev.abc") counts as
## older than its own release ("0.1.0").
static func is_newer(candidate: String, current: String) -> bool:
	var a := _parse(candidate)
	var b := _parse(current)
	for i in 3:
		if a[i] != b[i]:
			return a[i] > b[i]
	return a[3] == 0 and b[3] == 1  # same numbers: release beats pre-release


## [major, minor, patch, is_prerelease]
static func _parse(v: String) -> Array[int]:
	v = v.strip_edges().trim_prefix("v")
	var pre := 1 if v.contains("-") else 0
	var nums := v.get_slice("-", 0).split(".")
	var out: Array[int] = [0, 0, 0, pre]
	for i in mini(3, nums.size()):
		out[i] = nums[i].to_int()
	return out
