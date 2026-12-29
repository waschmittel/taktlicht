# Taktlicht Android App & `DreamService` Screen Saver

Thin Kotlin + NDK JNI project that wraps Taktlicht's shared Rust DSP + `wgpu` OLED engine (`crates/taktlicht-ffi`) as **both**:
1. **Standalone App (`TaktlichtActivity`):** Pure-black immersive fullscreen OLED visualizer launched from your home screen / app drawer (keeps screen awake, touch gesture controls).
2. **Android Screen Saver (`TaktlichtDreamService`):** Native Daydream Screen Saver selectable under **Settings → Display → Screen saver → Taktlicht**.

Both share the same `TaktlichtSurfaceController` and persistent `SharedPreferences` (`taktlicht_prefs`), so any visualizer, color scheme, display emulation, or audio mode chosen in the standalone app automatically applies to the Screen Saver as well.

## Prerequisites

- **Rust 1.88+** with Android targets and `cargo-ndk`:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
  cargo install cargo-ndk
  ```
- **Android Studio** (or Android SDK Platform 35, **NDK**, and **CMake 3.22.1**) + JDK 17.

## 1. Build `libtaktlicht_ffi.so` with `cargo-ndk`

Run from the Taktlicht repository root (ensure `ANDROID_NDK_HOME` is set or detected automatically by `cargo-ndk`):

```bash
cargo ndk \
  -t arm64-v8a \
  -t armeabi-v7a \
  -t x86_64 \
  -o android/app/src/main/jniLibs \
  build --release -p taktlicht-ffi
```

## 2. Build & Install the APK

Open `android/` directly in **Android Studio** (it includes `settings.gradle.kts`, `build.gradle.kts`, `gradle.properties`, and `app/build.gradle.kts`) and click **Run** (or run `gradle :app:assembleRelease` if Gradle 8.9+ is installed on your PATH).

## 3. Using Taktlicht on Android

1. **Standalone App:** Open **Taktlicht** from your app drawer. On first launch, allow `RECORD_AUDIO` and (on Android 10+) tap **Start** on the system audio-capture prompt to visualize live device playback (Spotify, YouTube Music, Bluetooth, etc.) via `AudioPlaybackCapture`.
   - **Swipe left / right:** Next / previous visualizer (all 25)
   - **Single tap:** Next color scheme (all 9)
   - **Double tap:** Cycle display emulation (`OLED Pure` → `CRT` → `CRT + Phosphor` → `VFD`)
   - **Long press:** Open the full **Configuration Dialog** (`TaktlichtSettingsActivity`: visualizer, palette, display mode, audio source — Device Audio / Microphone / Demo, demo-fallback-on-silence toggle, demo groove, `#00` VU bands, auto-cycle Off / Every N minutes / On Track Change via detected silence gap, color-scheme cycling with palette checklist, and visualizer cycle checklist)
2. **Screen Saver (`DreamService`):** Go to **Settings → Display → Screen saver** and select **Taktlicht** (tap the settings gear to open the same Configuration screen). It automatically uses your saved settings and live audio permission.

## Architecture

- `TaktlichtAudioCaptureService.kt` — Android 10+ `mediaProjection` foreground service capturing 48 kHz stereo PCM via `AudioPlaybackCaptureConfiguration`.
- `TaktlichtSurfaceController.kt` — Shared `SurfaceView` + `Choreographer` + thread-safe PCM queue (`AudioPlaybackCapture`, `AudioRecord` microphone, and `Visualizer(0)` fallback) used by both `TaktlichtActivity` and `TaktlichtDreamService`.
- `TaktlichtActivity.kt` — Standalone pure-black immersive fullscreen app (`MAIN` / `LAUNCHER`) with touch gesture controls and `RECORD_AUDIO` permission request.
- `TaktlichtSettingsActivity.kt` — Shared Configuration screen (`android:settingsActivity` for `DreamService`, and opened via long-press in standalone mode) exposing all options, minute-based auto-cycle, and visualizer cycle selection.
- `TaktlichtDreamService.kt` — Android `DreamService` Screen Saver.
- `TaktlichtPrefs.kt` — `SharedPreferences` persistence shared between app and Screen Saver.
- `taktlicht_jni.c` — Converts Android `Surface` to `ANativeWindow*` and delegates 100% of FFT, tempo-locked beat detection, visualizer layout, and Vulkan/GLES3 rendering to `crates/taktlicht-ffi` via `crates/taktlicht-ffi/include/taktlicht.h`.
