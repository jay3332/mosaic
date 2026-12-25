// The light from all around, as something to see. u[0] is the size, whether rays spread, and how blurred it is, u[1] to u[3]
// are the directions to the right, down and ahead, and u[5] is as for surfaces.
in vec2 v_place;
out vec4 result;

void main() {
    vec3 d = u[3].xyz;
    if (u[0].z != 0.0) {
        d += u[1].xyz * v_place.x + u[2].xyz * v_place.y;
    }
    Shine s;
    s.diffuse = reflected(turned(normalize(d), u[5].yz), u[0].w) * (u[5].x * u[5].w);
    s.mirrored = vec3(0.0);
    result = pixel_of(s, vec3(0.0), 1.0, false, false);
}
