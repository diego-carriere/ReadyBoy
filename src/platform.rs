//! The one place that knows the operating system: where the database lives, where messages go, how to quit and
//! what the Back key is. On desktop each function does what the code did before the Android port; the Android
//! bodies go through miniquad's JNI handles (`ACTIVITY`).
use std::path::PathBuf;

use macroquad::prelude::{KeyCode, is_key_pressed};

/// The database file: `$XDG_DATA_HOME/readyboy/readyboy.db`, else under `$HOME`; on Android the app's private
/// files directory, which needs no permission.
pub fn db_path() -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        crate::db::data_path(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
    }
    #[cfg(target_os = "android")]
    {
        android::files_dir().map(|d| d.join("readyboy.db"))
    }
}

/// One diagnostic line. Android discards stderr, so there it goes to logcat.
pub fn log(msg: &str) {
    #[cfg(not(target_os = "android"))]
    {
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "readyboy: {msg}");
    }
    // With one argument miniquad's macro does not format, so `{msg}` would be printed as is.
    #[cfg(target_os = "android")]
    macroquad::miniquad::warn!("readyboy: {}", msg);
}

/// Ends the app. miniquad ignores `order_quit` on Android, where the activity must finish and the process must
/// die: a second activity in the same process panics in quad-snd, so the next launch has to be a cold start.
pub fn quit() {
    #[cfg(not(target_os = "android"))]
    macroquad::miniquad::window::order_quit();
    #[cfg(target_os = "android")]
    android::quit();
}

/// Whether input is a touch screen: no hover, no key hints, every finger counts.
pub fn touch() -> bool {
    cfg!(target_os = "android")
}

/// Pixels per dp, Android's `DisplayMetrics.density`; 1.0 on desktop. Read once: a display-size change while the
/// app runs is not followed (shortcut: restart the app).
pub fn density() -> f32 {
    #[cfg(not(target_os = "android"))]
    {
        1.0
    }
    #[cfg(target_os = "android")]
    {
        static DENSITY: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
        *DENSITY.get_or_init(|| android::density().unwrap_or(2.625))
    }
}

/// Once at start-up: what midir and cpal need of the Android context. Nothing on desktop.
pub fn init() {
    #[cfg(target_os = "android")]
    android::init_context();
}

/// While a game runs: the screen stays on and the system bars hide on Android. Nothing on desktop.
pub fn set_game_screen(_on: bool) {
    #[cfg(target_os = "android")]
    android::set_game_screen(_on);
}

/// Escape, which stands for Android's Back key everywhere (miniquad reports Back as its own key).
pub fn escape_pressed() -> bool {
    is_key_pressed(KeyCode::Escape) || cfg!(target_os = "android") && is_key_pressed(KeyCode::Back)
}

#[cfg(target_os = "android")]
mod android {
    use std::ffi::CStr;
    use std::path::PathBuf;

    use macroquad::miniquad::native::android::ndk_utils::{call_object_method, call_void_method, get_utf_str};
    use macroquad::miniquad::native::android::{ACTIVITY, attach_jni_env};

    /// miniquad calls this once the activity exists; the game's `main` is the entry point it wants.
    #[unsafe(no_mangle)]
    pub extern "C" fn quad_main() {
        crate::main();
    }

    /// Gives `ndk-context` the VM and the activity (a global reference), as midir and cpal expect. Once, from `main`.
    pub fn init_context() {
        // SAFETY: JNI calls on the activity miniquad keeps as a global reference, from a thread it attached.
        unsafe {
            if ACTIVITY.is_null() {
                return;
            }
            let env = attach_jni_env();
            let mut vm = std::ptr::null_mut();
            (**env).GetJavaVM.unwrap()(env, &mut vm);
            ndk_context::initialize_android_context(vm.cast(), ACTIVITY.cast());
        }
    }

    /// `MainActivity.readyboyGame(on)`, from `tools/android/game_screen.java`.
    pub fn set_game_screen(on: bool) {
        // SAFETY: as in `files_dir`; the method posts to the UI thread itself.
        unsafe {
            if ACTIVITY.is_null() {
                return;
            }
            call_void_method!(attach_jni_env(), ACTIVITY, "readyboyGame", "(Z)V", i32::from(on));
        }
    }

    /// `getResources().getDisplayMetrics().density`.
    pub fn density() -> Option<f32> {
        // SAFETY: as in `files_dir`; the field read is `DisplayMetrics.density`, a public float.
        unsafe {
            if ACTIVITY.is_null() {
                return None;
            }
            let env = attach_jni_env();
            let res = call_object_method!(env, ACTIVITY, "getResources", "()Landroid/content/res/Resources;");
            let metrics = call_object_method!(env, res, "getDisplayMetrics", "()Landroid/util/DisplayMetrics;");
            let class = (**env).GetObjectClass.unwrap()(env, metrics);
            let field = (**env).GetFieldID.unwrap()(env, class, c"density".as_ptr(), c"F".as_ptr());
            let d = (**env).GetFloatField.unwrap()(env, metrics, field);
            (d > 0.0).then_some(d)
        }
    }

    /// `getFilesDir().getAbsolutePath()`; `None` when the activity or the directory is missing.
    pub fn files_dir() -> Option<PathBuf> {
        // SAFETY: JNI calls on the activity miniquad keeps as a global reference, from a thread it attached.
        unsafe {
            if ACTIVITY.is_null() {
                return None;
            }
            let env = attach_jni_env();
            let dir = call_object_method!(env, ACTIVITY, "getFilesDir", "()Ljava/io/File;");
            if dir.is_null() {
                return None;
            }
            let path = call_object_method!(env, dir, "getAbsolutePath", "()Ljava/lang/String;");
            (!path.is_null()).then(|| PathBuf::from(get_utf_str!(env, path)))
        }
    }

    /// `finish()` first, so the system does not restart the activity of the process it then sees die.
    pub fn quit() {
        // SAFETY: as in `files_dir`; `Activity.finish()` may be called from any thread.
        unsafe {
            if ACTIVITY.is_null() {
                return;
            }
            let env = attach_jni_env();
            call_void_method!(env, ACTIVITY, "finish", "()V");
            let class = (**env).FindClass.unwrap()(env, c"android/os/Process".as_ptr());
            let method = |name: &CStr, sig: &CStr| (**env).GetStaticMethodID.unwrap()(env, class, name.as_ptr(), sig.as_ptr());
            let pid = (**env).CallStaticIntMethod.unwrap()(env, class, method(c"myPid", c"()I"));
            (**env).CallStaticVoidMethod.unwrap()(env, class, method(c"killProcess", c"(I)V"), pid);
        }
    }
}
