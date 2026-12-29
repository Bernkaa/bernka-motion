/* Suite OpenFX memakai fungsi variadik; di sini argumennya dibongkar lalu diteruskan ke Rust. */
#include <stdarg.h>
#include <stdio.h>

typedef int OfxStatus;
enum { ErrBadHandle = 9 };

/* 0 = tidak dikenal, 1 = int, 2 = double, 3 = string; *dim = jumlah komponen. */
extern int bm_ofx_kind(void *param, int *dim);
extern OfxStatus bm_ofx_get(void *param, int has_time, double time, void **out);
extern OfxStatus bm_ofx_set(void *param, const double *num, const char *str);
extern OfxStatus bm_ofx_say(void *handle, const char *type, const char *text, int persistent);

static OfxStatus get(void *p, int has_time, double t, va_list ap) {
    void *out[4] = {0, 0, 0, 0};
    int dim = 0, i;
    if (!bm_ofx_kind(p, &dim)) return ErrBadHandle;
    for (i = 0; i < dim && i < 4; i++) out[i] = va_arg(ap, void *);
    return bm_ofx_get(p, has_time, t, out);
}
static OfxStatus set(void *p, va_list ap) {
    double num[4] = {0, 0, 0, 0};
    const char *str = 0;
    int dim = 0, i, k = bm_ofx_kind(p, &dim);
    if (!k) return ErrBadHandle;
    for (i = 0; i < dim && i < 4; i++) {
        if (k == 1) num[i] = va_arg(ap, int);
        else if (k == 2) num[i] = va_arg(ap, double);
        else str = va_arg(ap, const char *);
    }
    return bm_ofx_set(p, num, str);
}
OfxStatus bm_ofx_param_get(void *p, ...) {
    va_list ap; OfxStatus s;
    va_start(ap, p); s = get(p, 0, 0., ap); va_end(ap);
    return s;
}
OfxStatus bm_ofx_param_get_at(void *p, double t, ...) {
    va_list ap; OfxStatus s;
    va_start(ap, t); s = get(p, 1, t, ap); va_end(ap);
    return s;
}
OfxStatus bm_ofx_param_set(void *p, ...) {
    va_list ap; OfxStatus s;
    va_start(ap, p); s = set(p, ap); va_end(ap);
    return s;
}
OfxStatus bm_ofx_param_set_at(void *p, double t, ...) {
    va_list ap; OfxStatus s;
    va_start(ap, t); s = set(p, ap); va_end(ap);
    return s;
}
extern OfxStatus bm_ofx_slope(void *param, double a, double b, int area, void **out);
static OfxStatus slope(void *p, double a, double b, int area, va_list ap) {
    void *out[4] = {0, 0, 0, 0};
    int dim = 0, i;
    if (bm_ofx_kind(p, &dim) != 2) return 5;
    for (i = 0; i < dim && i < 4; i++) out[i] = va_arg(ap, void *);
    return bm_ofx_slope(p, a, b, area, out);
}
OfxStatus bm_ofx_param_derivative(void *p, double t, ...) {
    va_list ap; OfxStatus s;
    va_start(ap, t); s = slope(p, t - 0.5, t + 0.5, 0, ap); va_end(ap);
    return s;
}
OfxStatus bm_ofx_param_integral(void *p, double a, double b, ...) {
    va_list ap; OfxStatus s;
    va_start(ap, b); s = slope(p, a, b, 1, ap); va_end(ap);
    return s;
}

OfxStatus bm_ofx_message(void *h, const char *type, const char *id, const char *fmt, ...) {
    char b[2048];
    va_list ap;
    (void)id;
    b[0] = 0;
    if (fmt) { va_start(ap, fmt); vsnprintf(b, sizeof b, fmt, ap); va_end(ap); }
    return bm_ofx_say(h, type, b, 0);
}
OfxStatus bm_ofx_message_keep(void *h, const char *type, const char *id, const char *fmt, ...) {
    char b[2048];
    va_list ap;
    (void)id;
    b[0] = 0;
    if (fmt) { va_start(ap, fmt); vsnprintf(b, sizeof b, fmt, ap); va_end(ap); }
    return bm_ofx_say(h, type, b, 1);
}
