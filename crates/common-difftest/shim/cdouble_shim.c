// The operations of C on a double, compiled with mpv's flags.
#include <math.h>
#include <stdbool.h>
#include <stdint.h>

double dt_double_neg(double a) { return -a; }
double dt_double_abs(double a) { return fabs(a); }
double dt_double_add(double a, double b) { return a + b; }
double dt_double_sub(double a, double b) { return a - b; }
double dt_double_mul(double a, double b) { return a * b; }
double dt_double_div(double a, double b) { return a / b; }
bool dt_double_lt(double a, double b) { return a < b; }
double dt_double_from_i64(int64_t v) { return v; }
int64_t dt_double_to_i64(double a) { return a; }
int64_t dt_double_lrint(double a) { return lrint(a); }
double dt_double_floor(double a) { return floor(a); }
double dt_float_to_double(float a) { return a; }
float dt_double_to_float(double a) { return a; }
