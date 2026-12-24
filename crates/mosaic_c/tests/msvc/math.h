#pragma once
double floor(double x);
double ceil(double x);
double trunc(double x);
double fabs(double x);
double fmod(double x, double y);
double sqrt(double x);
float sqrtf(float x);
float floorf(float x);
float ceilf(float x);
float fabsf(float x);
double pow(double x, double y);
#define INFINITY ((float)(1e+300 * 1e+300))
#define NAN (-(float)(INFINITY * 0.0F))
#define HUGE_VAL ((double)INFINITY)
#define isfinite(x) ((x) - (x) == 0)
