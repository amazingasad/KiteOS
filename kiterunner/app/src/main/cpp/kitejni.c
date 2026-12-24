/* Role: JNI shim — maps dev.kiteos.runner.NativeBridge methods onto the Rust engine's C ABI (kite_*). */
#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <android/bitmap.h>

/* ---- Rust engine C ABI (kiteos/runner-lib/src/lib.rs) ---- */
typedef struct Instance Instance;
extern int32_t kite_rom_inspect(const uint8_t *data, int32_t len, uint8_t *out, int32_t cap);
extern Instance *kite_create(const uint8_t *zip, int32_t zip_len, int32_t w, int32_t h, const uint8_t *storage, int32_t storage_len, int32_t online);
extern int32_t kite_last_error(uint8_t *out, int32_t cap);
extern void kite_destroy(Instance *p);
extern int32_t kite_step(Instance *p, int64_t now_ms);
extern void kite_size(Instance *p, int32_t *w, int32_t *h);
extern void kite_blit(Instance *p, uint32_t *dst, int32_t stride_px);
extern void kite_touch(Instance *p, int32_t id, float x, float y, int32_t phase, int64_t t_ms);
extern void kite_key(Instance *p, int32_t kind, int32_t value, int32_t pressed);
extern int32_t kite_audio_read(Instance *p, int16_t *out, int32_t max_frames);
extern int32_t kite_http_next(Instance *p, uint32_t *id_out, uint8_t *buf, int32_t cap);
extern void kite_http_done(Instance *p, uint32_t id, const uint8_t *data, int32_t len, int32_t ok);
extern void kite_set_online(Instance *p, int32_t online);
extern void kite_set_battery(Instance *p, int32_t pct, int32_t charging);
extern void kite_set_insets(Instance *p, float top, float right, float bottom, float left);
extern void kite_set_density(Instance *p, float density);
extern void kite_flush(Instance *p);
extern int32_t kite_push_file(Instance *p, const uint8_t *path, int32_t path_len, const uint8_t *data, int32_t len);
extern int32_t kite_file_size(Instance *p, const uint8_t *path, int32_t path_len);
extern int32_t kite_read_file(Instance *p, const uint8_t *path, int32_t path_len, uint8_t *buf, int32_t cap);
extern int32_t kite_storage_size(Instance *p);
extern int32_t kite_storage_copy(Instance *p, uint8_t *out, int32_t cap);
extern int32_t kite_take_log(Instance *p, uint8_t *out, int32_t cap);
extern int32_t kite_take_power(Instance *p);
extern int32_t kite_take_vibrations(Instance *p);
extern int32_t kite_brightness(Instance *p);
extern int32_t kite_take_export(Instance *p, uint8_t *name, int32_t name_cap, uint8_t *data, int32_t data_cap);
extern void kite_screenshot(Instance *p);
extern void kite_lock(Instance *p);
extern int32_t kite_launch(Instance *p, const uint8_t *id, int32_t len);

#define J(name) JNIEXPORT JNICALL Java_dev_kiteos_runner_NativeBridge_##name
#define P(h) ((Instance *)(intptr_t)(h))

/* Strings cross the boundary as UTF-8 byte arrays (JNI NewStringUTF wants *modified* UTF-8). */
static jbyteArray make_bytes(JNIEnv *env, const uint8_t *buf, int32_t n) {
    if (n < 0) n = 0;
    jbyteArray a = (*env)->NewByteArray(env, n);
    if (a && n > 0) (*env)->SetByteArrayRegion(env, a, 0, n, (const jbyte *)buf);
    return a;
}

jbyteArray J(nativeInspect)(JNIEnv *env, jobject self, jbyteArray zip) {
    (void)self;
    jsize n = (*env)->GetArrayLength(env, zip);
    jbyte *p = (*env)->GetByteArrayElements(env, zip, NULL);
    uint8_t out[1024];
    int32_t w = kite_rom_inspect((const uint8_t *)p, (int32_t)n, out, (int32_t)sizeof(out) - 1);
    (*env)->ReleaseByteArrayElements(env, zip, p, JNI_ABORT);
    return make_bytes(env, out, w);
}

jlong J(nativeCreate)(JNIEnv *env, jobject self, jbyteArray zip, jint w, jint h, jbyteArray storage, jboolean online) {
    (void)self;
    jsize n = (*env)->GetArrayLength(env, zip);
    jbyte *p = (*env)->GetByteArrayElements(env, zip, NULL);
    jbyte *sp = NULL;
    jsize sn = 0;
    if (storage) {
        sn = (*env)->GetArrayLength(env, storage);
        sp = (*env)->GetByteArrayElements(env, storage, NULL);
    }
    Instance *i = kite_create((const uint8_t *)p, (int32_t)n, w, h, (const uint8_t *)sp, (int32_t)sn, online ? 1 : 0);
    if (sp) (*env)->ReleaseByteArrayElements(env, storage, sp, JNI_ABORT);
    (*env)->ReleaseByteArrayElements(env, zip, p, JNI_ABORT);
    return (jlong)(intptr_t)i;
}

jbyteArray J(nativeLastError)(JNIEnv *env, jobject self) {
    (void)self;
    uint8_t out[512];
    int32_t n = kite_last_error(out, (int32_t)sizeof(out) - 1);
    return make_bytes(env, out, n);
}

void J(nativeDestroy)(JNIEnv *env, jobject self, jlong h) { (void)env; (void)self; kite_destroy(P(h)); }

jint J(nativeStep)(JNIEnv *env, jobject self, jlong h, jlong nowMs) { (void)env; (void)self; return kite_step(P(h), nowMs); }

/* Copies the last frame into an ARGB_8888 bitmap. Returns 0 on success. */
jint J(nativeRender)(JNIEnv *env, jobject self, jlong h, jobject bitmap) {
    (void)self;
    AndroidBitmapInfo info;
    if (AndroidBitmap_getInfo(env, bitmap, &info) != ANDROID_BITMAP_RESULT_SUCCESS) return -1;
    if (info.format != ANDROID_BITMAP_FORMAT_RGBA_8888) return -2;
    int32_t w = 0, hh = 0;
    kite_size(P(h), &w, &hh);
    if ((int32_t)info.width != w || (int32_t)info.height != hh) return -3;
    void *px = NULL;
    if (AndroidBitmap_lockPixels(env, bitmap, &px) != ANDROID_BITMAP_RESULT_SUCCESS) return -4;
    kite_blit(P(h), (uint32_t *)px, (int32_t)(info.stride / 4));
    AndroidBitmap_unlockPixels(env, bitmap);
    return 0;
}

void J(nativeTouch)(JNIEnv *env, jobject self, jlong h, jint id, jfloat x, jfloat y, jint phase, jlong t) {
    (void)env; (void)self;
    kite_touch(P(h), id, x, y, phase, t);
}

void J(nativeKey)(JNIEnv *env, jobject self, jlong h, jint kind, jint value, jboolean pressed) {
    (void)env; (void)self;
    kite_key(P(h), kind, value, pressed ? 1 : 0);
}

jint J(nativeAudioRead)(JNIEnv *env, jobject self, jlong h, jshortArray out, jint frames) {
    (void)self;
    jsize cap = (*env)->GetArrayLength(env, out) / 2;
    if (frames > cap) frames = cap;
    jshort *p = (*env)->GetShortArrayElements(env, out, NULL);
    int32_t n = kite_audio_read(P(h), (int16_t *)p, frames);
    (*env)->ReleaseShortArrayElements(env, out, p, 0);
    return n;
}

/* Returns UTF-8 "id\nurl" or null when no request is pending. */
jbyteArray J(nativeHttpNext)(JNIEnv *env, jobject self, jlong h) {
    (void)self;
    uint32_t id = 0;
    enum { HTTP_CAP = 65536 };
    uint8_t *buf = (uint8_t *)malloc(HTTP_CAP + 16);
    if (!buf) return NULL;
    int32_t n = kite_http_next(P(h), &id, buf + 12, HTTP_CAP);
    if (n < 0) { free(buf); return NULL; }
    int k = 0;
    char num[12];
    uint32_t v = id;
    int len = 0;
    if (v == 0) num[len++] = '0';
    while (v > 0) { num[len++] = (char)('0' + v % 10); v /= 10; }
    while (len > 0) buf[k++] = (uint8_t)num[--len];
    buf[k++] = '\n';
    memmove(buf + k, buf + 12, (size_t)n);
    jbyteArray out = make_bytes(env, buf, k + n);
    free(buf);
    return out;
}

void J(nativeHttpDone)(JNIEnv *env, jobject self, jlong h, jint id, jbyteArray data, jboolean ok) {
    (void)self;
    jsize n = data ? (*env)->GetArrayLength(env, data) : 0;
    jbyte *p = data ? (*env)->GetByteArrayElements(env, data, NULL) : NULL;
    kite_http_done(P(h), (uint32_t)id, (const uint8_t *)p, (int32_t)n, ok ? 1 : 0);
    if (p) (*env)->ReleaseByteArrayElements(env, data, p, JNI_ABORT);
}

void J(nativeSetOnline)(JNIEnv *env, jobject self, jlong h, jboolean on) { (void)env; (void)self; kite_set_online(P(h), on ? 1 : 0); }
void J(nativeSetBattery)(JNIEnv *env, jobject self, jlong h, jint pct, jboolean chg) { (void)env; (void)self; kite_set_battery(P(h), pct, chg ? 1 : 0); }
void J(nativeSetInsets)(JNIEnv *env, jobject self, jlong h, jfloat t, jfloat r, jfloat b, jfloat l) { (void)env; (void)self; kite_set_insets(P(h), t, r, b, l); }
void J(nativeSetDensity)(JNIEnv *env, jobject self, jlong h, jfloat d) { (void)env; (void)self; kite_set_density(P(h), d); }
jboolean J(nativePushFile)(JNIEnv *env, jobject self, jlong h, jstring path, jbyteArray data) {
    (void)self;
    const char *cp = (*env)->GetStringUTFChars(env, path, NULL);
    if (!cp) return JNI_FALSE;
    jsize n = data ? (*env)->GetArrayLength(env, data) : 0;
    jbyte *p = data ? (*env)->GetByteArrayElements(env, data, NULL) : NULL;
    int32_t ok = kite_push_file(P(h), (const uint8_t *)cp, (int32_t)strlen(cp), (const uint8_t *)p, (int32_t)n);
    if (p) (*env)->ReleaseByteArrayElements(env, data, p, JNI_ABORT);
    (*env)->ReleaseStringUTFChars(env, path, cp);
    return ok ? JNI_TRUE : JNI_FALSE;
}

/* OS file contents, or null when the file does not exist. */
jbyteArray J(nativePullFile)(JNIEnv *env, jobject self, jlong h, jstring path) {
    (void)self;
    const char *cp = (*env)->GetStringUTFChars(env, path, NULL);
    if (!cp) return NULL;
    int32_t plen = (int32_t)strlen(cp);
    int32_t n = kite_file_size(P(h), (const uint8_t *)cp, plen);
    jbyteArray arr = NULL;
    if (n >= 0) {
        uint8_t *tmp = (uint8_t *)malloc(n > 0 ? (size_t)n : 1);
        if (tmp) {
            int32_t got = kite_read_file(P(h), (const uint8_t *)cp, plen, tmp, n > 0 ? n : 1);
            if (got >= 0) {
                arr = (*env)->NewByteArray(env, got);
                (*env)->SetByteArrayRegion(env, arr, 0, got, (const jbyte *)tmp);
            }
            free(tmp);
        }
    }
    (*env)->ReleaseStringUTFChars(env, path, cp);
    return arr;
}

void J(nativeFlush)(JNIEnv *env, jobject self, jlong h) { (void)env; (void)self; kite_flush(P(h)); }

/* Pending user-data snapshot, or null when nothing new. */
jbyteArray J(nativeStorage)(JNIEnv *env, jobject self, jlong h) {
    (void)self;
    int32_t n = kite_storage_size(P(h));
    if (n <= 0) return NULL;
    uint8_t *tmp = (uint8_t *)malloc((size_t)n);
    if (!tmp) return NULL;
    int32_t got = kite_storage_copy(P(h), tmp, n);
    jbyteArray arr = NULL;
    if (got > 0) {
        arr = (*env)->NewByteArray(env, got);
        (*env)->SetByteArrayRegion(env, arr, 0, got, (const jbyte *)tmp);
    }
    free(tmp);
    return arr;
}

jbyteArray J(nativeTakeLog)(JNIEnv *env, jobject self, jlong h) {
    (void)self;
    uint8_t buf[16384];
    int32_t n = kite_take_log(P(h), buf, (int32_t)sizeof(buf) - 1);
    if (n <= 0) return NULL;
    /* do not cut a UTF-8 sequence in half: drop a trailing partial line */
    return make_bytes(env, buf, n);
}

jint J(nativeTakePower)(JNIEnv *env, jobject self, jlong h) { (void)env; (void)self; return kite_take_power(P(h)); }
jint J(nativeTakeVibrations)(JNIEnv *env, jobject self, jlong h) { (void)env; (void)self; return kite_take_vibrations(P(h)); }
jint J(nativeBrightness)(JNIEnv *env, jobject self, jlong h) { (void)env; (void)self; return kite_brightness(P(h)); }
void J(nativeScreenshot)(JNIEnv *env, jobject self, jlong h) { (void)env; (void)self; kite_screenshot(P(h)); }
void J(nativeLock)(JNIEnv *env, jobject self, jlong h) { (void)env; (void)self; kite_lock(P(h)); }

/* Next exported file as bytes: NAME '\0' DATA, or null. */
jbyteArray J(nativeTakeExport)(JNIEnv *env, jobject self, jlong h) {
    (void)self;
    const int32_t cap = 8 * 1024 * 1024;
    uint8_t name[128];
    uint8_t *data = (uint8_t *)malloc((size_t)cap);
    if (!data) return NULL;
    int32_t n = kite_take_export(P(h), name, (int32_t)sizeof(name), data, cap);
    jbyteArray arr = NULL;
    if (n >= 0) {
        size_t nl = strlen((const char *)name);
        arr = (*env)->NewByteArray(env, (jsize)(nl + 1 + (size_t)n));
        (*env)->SetByteArrayRegion(env, arr, 0, (jsize)nl, (const jbyte *)name);
        jbyte zero = 0;
        (*env)->SetByteArrayRegion(env, arr, (jsize)nl, 1, &zero);
        (*env)->SetByteArrayRegion(env, arr, (jsize)(nl + 1), n, (const jbyte *)data);
    }
    free(data);
    return arr;
}

jint J(nativeLaunch)(JNIEnv *env, jobject self, jlong h, jstring id) {
    (void)self;
    const char *s = (*env)->GetStringUTFChars(env, id, NULL);
    int32_t r = kite_launch(P(h), (const uint8_t *)s, (int32_t)strlen(s));
    (*env)->ReleaseStringUTFChars(env, id, s);
    return r;
}
