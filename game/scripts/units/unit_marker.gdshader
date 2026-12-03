// SPDX-License-Identifier: AGPL-3.0-or-later
// Map markers: camera-facing quads a fixed number of pixels wide, drawn over everything, fading in
// as the camera moves away so close views show the units themselves.
shader_type spatial;
render_mode unshaded, depth_test_disabled, cull_disabled, blend_mix, shadows_disabled, fog_disabled;

uniform sampler2D shape : source_color, filter_linear;
uniform float size_px = 10.0;
uniform float fade_near = 70.0;
uniform float fade_far = 160.0;

varying float fade;

void vertex() {
	vec4 centre = MODELVIEW_MATRIX * vec4(0.0, 0.0, 0.0, 1.0);
	fade = smoothstep(fade_near, fade_far, length(centre.xyz));
	// View-space size of size_px pixels at this depth.
	float s = size_px * 2.0 * -centre.z / (PROJECTION_MATRIX[1][1] * VIEWPORT_SIZE.y);
	POSITION = PROJECTION_MATRIX * vec4(centre.xyz + vec3(VERTEX.xy * s, 0.0), 1.0);
}

void fragment() {
	vec4 t = texture(shape, UV);
	ALBEDO = COLOR.rgb * t.rgb;
	ALPHA = t.a * COLOR.a * fade;
}
