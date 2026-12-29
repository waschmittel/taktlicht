/* Android NDK JNI bridge mapping Kotlin Surface/PCM/Config calls directly to taktlicht.h (libtaktlicht_ffi.so). */

#include <android/native_window_jni.h>
#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include "taktlicht.h"

typedef struct AndroidEngineBox {
    TaktlichtEngine *engine;
    ANativeWindow *window;
} AndroidEngineBox;

static jstring cstr_to_jstring(JNIEnv *env, const char *s) {
    return (*env)->NewStringUTF(env, s ? s : "");
}

JNIEXPORT jlong JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeCreate(
    JNIEnv *env,
    jclass clazz,
    jobject surface,
    jint width,
    jint height,
    jfloat scale,
    jdouble initialEpochSecs
) {
    (void)clazz;
    ANativeWindow *win = ANativeWindow_fromSurface(env, surface);
    if (!win) {
        return 0;
    }
    TaktlichtEngine *eng = taktlicht_engine_create_android_window(
        (void *)win,
        (uint32_t)(width > 0 ? width : 1),
        (uint32_t)(height > 0 ? height : 1),
        scale,
        initialEpochSecs
    );
    if (!eng) {
        ANativeWindow_release(win);
        return 0;
    }
    AndroidEngineBox *box = (AndroidEngineBox *)malloc(sizeof(AndroidEngineBox));
    if (!box) {
        taktlicht_engine_destroy(eng);
        ANativeWindow_release(win);
        return 0;
    }
    box->engine = eng;
    box->window = win;
    return (jlong)(uintptr_t)box;
}

JNIEXPORT void JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeResize(
    JNIEnv *env, jclass clazz, jlong handle, jint width, jint height, jfloat scale
) {
    (void)env; (void)clazz;
    AndroidEngineBox *box = (AndroidEngineBox *)(uintptr_t)handle;
    if (!box) return;
    taktlicht_engine_resize(
        box->engine,
        (uint32_t)(width > 0 ? width : 1),
        (uint32_t)(height > 0 ? height : 1),
        scale
    );
}

JNIEXPORT void JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeConfigure(
    JNIEnv *env, jclass clazz, jlong handle,
    jint visualizer, jint palette, jint display, jint groove,
    jint vuBands, jboolean demoMode, jint autoCycleMinutes,
    jboolean autoCycleTrackChange, jint cycleMask,
    jboolean cyclePalettes, jint paletteCycleMask,
    jboolean showNowPlaying
) {
    (void)env; (void)clazz;
    AndroidEngineBox *box = (AndroidEngineBox *)(uintptr_t)handle;
    if (!box) return;
    TaktlichtEngine *eng = box->engine;
    taktlicht_engine_set_visualizer(eng, (uint32_t)visualizer);
    taktlicht_engine_set_palette(eng, (uint32_t)palette);
    taktlicht_engine_set_display(eng, (uint32_t)display);
    taktlicht_engine_set_groove(eng, (uint32_t)groove);
    taktlicht_engine_set_vu_bands(eng, (uint32_t)(vuBands > 0 ? vuBands : 24));
    taktlicht_engine_set_demo_mode(eng, demoMode == JNI_TRUE);
    taktlicht_engine_set_auto_cycle_minutes(eng, (uint32_t)(autoCycleMinutes > 0 ? autoCycleMinutes : 0));
    taktlicht_engine_set_auto_cycle_track_change(eng, autoCycleTrackChange == JNI_TRUE);
    taktlicht_engine_set_cycle_mask(eng, (uint32_t)cycleMask);
    taktlicht_engine_set_cycle_palettes(eng, cyclePalettes == JNI_TRUE);
    taktlicht_engine_set_palette_cycle_mask(eng, (uint32_t)paletteCycleMask);
    taktlicht_engine_set_show_now_playing(eng, showNowPlaying == JNI_TRUE);
}

JNIEXPORT void JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeSetDemoMode(
    JNIEnv *env, jclass clazz, jlong handle, jboolean demoMode
) {
    (void)env; (void)clazz;
    AndroidEngineBox *box = (AndroidEngineBox *)(uintptr_t)handle;
    if (!box) return;
    taktlicht_engine_set_demo_mode(box->engine, demoMode == JNI_TRUE);
}

JNIEXPORT void JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeSetNowPlaying(
    JNIEnv *env, jclass clazz, jlong handle,
    jstring title, jstring artist,
    jfloat elapsedSecs, jfloat durationSecs, jboolean isPlaying,
    jbyteArray artworkLuma
) {
    (void)clazz;
    AndroidEngineBox *box = (AndroidEngineBox *)(uintptr_t)handle;
    if (!box) return;

    const char *title_c = title ? (*env)->GetStringUTFChars(env, title, NULL) : NULL;
    const char *artist_c = artist ? (*env)->GetStringUTFChars(env, artist, NULL) : NULL;
    jbyte *luma_ptr = NULL;
    jsize luma_len = 0;
    if (artworkLuma) {
        luma_len = (*env)->GetArrayLength(env, artworkLuma);
        if (luma_len > 0) {
            luma_ptr = (*env)->GetByteArrayElements(env, artworkLuma, NULL);
        }
    }

    taktlicht_engine_set_now_playing(
        box->engine,
        title_c,
        artist_c,
        elapsedSecs,
        durationSecs,
        isPlaying == JNI_TRUE,
        (const uint8_t *)luma_ptr,
        (size_t)(luma_ptr ? luma_len : 0)
    );

    if (luma_ptr) {
        (*env)->ReleaseByteArrayElements(env, artworkLuma, luma_ptr, JNI_ABORT);
    }
    if (artist_c) {
        (*env)->ReleaseStringUTFChars(env, artist, artist_c);
    }
    if (title_c) {
        (*env)->ReleaseStringUTFChars(env, title, title_c);
    }
}

JNIEXPORT void JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeClearNowPlaying(
    JNIEnv *env, jclass clazz, jlong handle
) {
    (void)env; (void)clazz;
    AndroidEngineBox *box = (AndroidEngineBox *)(uintptr_t)handle;
    if (!box) return;
    taktlicht_engine_clear_now_playing(box->engine);
}

JNIEXPORT void JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativePushPcm(
    JNIEnv *env, jclass clazz, jlong handle, jfloatArray samples, jint channels, jint sampleRate
) {
    (void)clazz;
    AndroidEngineBox *box = (AndroidEngineBox *)(uintptr_t)handle;
    if (!box || !samples) return;
    jsize len = (*env)->GetArrayLength(env, samples);
    if (len <= 0) return;
    jfloat *ptr = (*env)->GetFloatArrayElements(env, samples, NULL);
    if (!ptr) return;
    taktlicht_engine_push_pcm(
        box->engine,
        ptr,
        (size_t)len,
        (uint32_t)(channels > 0 ? channels : 1),
        (uint32_t)(sampleRate > 0 ? sampleRate : 48000)
    );
    (*env)->ReleaseFloatArrayElements(env, samples, ptr, JNI_ABORT);
}

JNIEXPORT jboolean JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeRenderFrame(
    JNIEnv *env, jclass clazz, jlong handle, jfloat dt, jdouble nowEpochSecs, jint hour, jint minute
) {
    (void)env; (void)clazz;
    AndroidEngineBox *box = (AndroidEngineBox *)(uintptr_t)handle;
    if (!box) return JNI_FALSE;
    bool ok = taktlicht_engine_render_frame(
        box->engine,
        dt,
        nowEpochSecs,
        (uint8_t)hour,
        (uint8_t)minute
    );
    return ok ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT void JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeDestroy(
    JNIEnv *env, jclass clazz, jlong handle
) {
    (void)env; (void)clazz;
    AndroidEngineBox *box = (AndroidEngineBox *)(uintptr_t)handle;
    if (!box) return;
    taktlicht_engine_destroy(box->engine);
    ANativeWindow_release(box->window);
    free(box);
}

JNIEXPORT jint JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeVisualizerCount(JNIEnv *env, jclass clazz) {
    (void)env; (void)clazz;
    return (jint)taktlicht_visualizer_count();
}

JNIEXPORT jstring JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeVisualizerName(JNIEnv *env, jclass clazz, jint index) {
    (void)clazz;
    return cstr_to_jstring(env, taktlicht_visualizer_name((uint32_t)index));
}

JNIEXPORT jint JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativePaletteCount(JNIEnv *env, jclass clazz) {
    (void)env; (void)clazz;
    return (jint)taktlicht_palette_count();
}

JNIEXPORT jstring JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativePaletteName(JNIEnv *env, jclass clazz, jint index) {
    (void)clazz;
    return cstr_to_jstring(env, taktlicht_palette_name((uint32_t)index));
}

JNIEXPORT jint JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeDisplayCount(JNIEnv *env, jclass clazz) {
    (void)env; (void)clazz;
    return (jint)taktlicht_display_count();
}

JNIEXPORT jstring JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeDisplayName(JNIEnv *env, jclass clazz, jint index) {
    (void)clazz;
    return cstr_to_jstring(env, taktlicht_display_name((uint32_t)index));
}

JNIEXPORT jint JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeGrooveCount(JNIEnv *env, jclass clazz) {
    (void)env; (void)clazz;
    return (jint)taktlicht_groove_count();
}

JNIEXPORT jstring JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeGrooveName(JNIEnv *env, jclass clazz, jint index) {
    (void)clazz;
    return cstr_to_jstring(env, taktlicht_groove_name((uint32_t)index));
}

JNIEXPORT jint JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeAllVisualizersMask(JNIEnv *env, jclass clazz) {
    (void)env; (void)clazz;
    return (jint)taktlicht_visualizer_all_mask();
}

JNIEXPORT jint JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeClocksMask(JNIEnv *env, jclass clazz) {
    (void)env; (void)clazz;
    return (jint)taktlicht_visualizer_clocks_mask();
}

JNIEXPORT jint JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeAudioOnlyMask(JNIEnv *env, jclass clazz) {
    (void)env; (void)clazz;
    return (jint)taktlicht_visualizer_audio_only_mask();
}

JNIEXPORT jint JNICALL
Java_dev_taktlicht_dream_TaktlichtNative_nativeAllPalettesMask(JNIEnv *env, jclass clazz) {
    (void)env; (void)clazz;
    return (jint)taktlicht_palette_all_mask();
}
