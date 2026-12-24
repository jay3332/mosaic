#pragma once

#define NAN __builtin_nanf("")
#define INFINITY __builtin_inff()
#define HUGE_VAL __builtin_huge_val()
#define M_PI 3.14159265358979323846
#define isnan(x) __builtin_isnan(x)
#define isinf(x) __builtin_isinf(x)
#define isfinite(x) __builtin_isfinite(x)
#define signbit(x) __builtin_signbit(x)

#define MOS_MATH(name) double name(double); float name##f(float);
MOS_MATH(acos) MOS_MATH(asin) MOS_MATH(atan) MOS_MATH(cbrt) MOS_MATH(ceil) MOS_MATH(cos) MOS_MATH(cosh) MOS_MATH(exp) MOS_MATH(exp2)
MOS_MATH(expm1) MOS_MATH(fabs) MOS_MATH(floor) MOS_MATH(log) MOS_MATH(log10) MOS_MATH(log1p) MOS_MATH(log2) MOS_MATH(rint) MOS_MATH(round)
MOS_MATH(sin) MOS_MATH(sinh) MOS_MATH(sqrt) MOS_MATH(tan) MOS_MATH(tanh) MOS_MATH(trunc)
#undef MOS_MATH
double atan2(double, double);
float atan2f(float, float);
double copysign(double, double);
float copysignf(float, float);
double fmax(double, double);
float fmaxf(float, float);
double fmin(double, double);
float fminf(float, float);
double fmod(double, double);
float fmodf(float, float);
double hypot(double, double);
float hypotf(float, float);
double ldexp(double, int);
float ldexpf(float, int);
double pow(double, double);
float powf(float, float);
