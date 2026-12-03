// SPDX-License-Identifier: AGPL-3.0-or-later
// Tracer streaks: additive, bright enough for the glow pass, and never thinner than `min_px` on
// screen, so tracers stay visible across the battlefield as real ones do. The instance's basis is
// (side, up, forward × length); the mesh is a 0.15 m-wide box.
shader_type spatial;
render_mode unshaded, blend_add, cull_disabled, shadows_disabled, depth_draw_never, fog_disabled;

uniform float min_px = 2.0;
uniform float width_m = 0.15;
uniform float brightness = 1.0;

void vertex() {
	vec4 c = MODELVIEW_MATRIX * vec4(0.0, 0.0, 0.0, 1.0);
	float depth = max(-c.z, 0.1);
	float px_per_m = VIEWPORT_SIZE.y * PROJECTION_MATRIX[1][1] / (2.0 * depth);
	VERTEX.xy *= max(1.0, min_px / (width_m * px_per_m));
}

void fragment() {
	ALBEDO = COLOR.rgb * brightness;
}
