//! What Rust asks of the activity, which is written in Java.

use jni::errors::Result;
use jni::objects::{JClass, JObject, JObjectArray, JString};
use jni::refs::Global;
use jni::strings::JNIStr;
use jni::{Env, JavaVM, jni_sig, jni_str};

use super::log;
use crate::options::Notification;

pub(super) struct Activity(Global<JObject<'static>>);

impl Activity {
    pub(super) fn new(env: &Env, object: &JObject) -> Result<Self> {
        Ok(Self(env.new_global_ref(object)?))
    }

    pub(super) fn is(&self, env: &Env, object: &JObject) -> bool {
        env.is_same_object(&self.0, object).unwrap_or(false)
    }

    /// Runs something that uses Java. Nothing here may be borrowed that the activity needs when it calls back.
    fn with<R>(&self, call: impl FnOnce(&mut Env, &JObject) -> Result<R>) -> Option<R> {
        let result = JavaVM::singleton()
            .and_then(|vm| vm.attach_current_thread(|env| call(env, self.0.as_obj())));
        result
            .inspect_err(|e| log(&format!("the activity failed: {e}")))
            .ok()
    }

    /// The same with one of the classes that only some programs have in their package.
    fn part<R>(&self, name: &str, call: impl FnOnce(&mut Env, &JObject) -> Result<R>) -> Option<R> {
        self.with(|env, this| {
            let name = env.new_string(name)?;
            let signature = jni_sig!((name: JString) -> dev.mosaic.Part);
            let arguments = [(&name).into()];
            let part = env.call_method(this, jni_str!("part"), signature, &arguments)?;
            call(env, &part.l()?)
        })
    }

    fn simple(&self, name: &JNIStr) {
        self.with(|env, this| {
            env.call_method(this, name, jni_sig!(() -> void), &[])
                .map(drop)
        });
    }

    fn flag(&self, name: &JNIStr, on: bool) {
        self.with(|env, this| {
            env.call_method(this, name, jni_sig!((on: jboolean) -> void), &[on.into()])
                .map(drop)
        });
    }

    pub(super) fn request_frame(&self) {
        self.simple(jni_str!("requestFrame"));
    }

    pub(super) fn finish(&self) {
        self.simple(jni_str!("finish"));
    }

    pub(super) fn set_transparent(&self) {
        self.simple(jni_str!("setTransparent"));
    }

    pub(super) fn set_fullscreen(&self, on: bool) {
        self.flag(jni_str!("setFullscreen"), on);
    }

    pub(super) fn keep_awake(&self, on: bool) {
        self.flag(jni_str!("keepAwake"), on);
    }

    /// The answer comes as a call. False if there will be none.
    pub(super) fn ask_location(&self, exact: bool, reason: &str) -> bool {
        self.part("Position", |env, position| {
            let reason = env.new_string(reason)?;
            env.call_method(
                position,
                jni_str!("ask"),
                jni_sig!((exact: jboolean, reason: JString) -> void),
                &[exact.into(), (&reason).into()],
            )
            .map(drop)
        })
        .is_some()
    }

    /// Places come as calls. False if there will be none.
    pub(super) fn locate(&self, exact: Option<bool>) -> bool {
        self.part("Position", |env, position| {
            env.call_method(
                position,
                jni_str!("locate"),
                jni_sig!((on: jboolean, exact: jboolean) -> void),
                &[exact.is_some().into(), (exact == Some(true)).into()],
            )
            .map(drop)
        })
        .is_some()
    }

    /// Shows what was there before.
    pub(super) fn to_back(&self) {
        self.with(|env, this| {
            let name = jni_str!("moveTaskToBack");
            env.call_method(
                this,
                name,
                jni_sig!((always: jboolean) -> jboolean),
                &[true.into()],
            )
            .map(drop)
        });
    }

    pub(super) fn set_title(&self, title: &str) {
        self.with(|env, this| {
            let title = env.new_string(title)?;
            let name = jni_str!("setTitle");
            env.call_method(
                this,
                name,
                jni_sig!((title: java.lang.CharSequence) -> void),
                &[(&title).into()],
            )
            .map(drop)
        });
    }

    pub(super) fn set_pointer(&self, kind: i32) {
        self.with(|env, this| {
            env.call_method(
                this,
                jni_str!("setPointer"),
                jni_sig!((kind: jint) -> void),
                &[kind.into()],
            )
            .map(drop)
        });
    }

    /// The number is that of a case of `Tap`.
    pub(super) fn tap(&self, number: i32) {
        self.with(|env, this| {
            env.call_method(
                this,
                jni_str!("tap"),
                jni_sig!((number: jint) -> void),
                &[number.into()],
            )
            .map(drop)
        });
    }

    pub(super) fn start_field(&self, kind: i32, enter: i32) {
        self.with(|env, this| {
            let arguments = [kind.into(), enter.into()];
            env.call_method(
                this,
                jni_str!("startField"),
                jni_sig!((kind: jint, enter: jint) -> void),
                &arguments,
            )
            .map(drop)
        });
    }

    pub(super) fn stop_field(&self) {
        self.simple(jni_str!("stopField"));
    }

    pub(super) fn show_keyboard(&self) {
        self.simple(jni_str!("showKeyboard"));
    }

    /// The caret is at x and y, with this height, in pixels of the screen. With `restart` the input method forgets what it knows of the text.
    pub(super) fn update_field(&self, restart: bool, caret: [f32; 3]) {
        self.with(|env, this| {
            let signature =
                jni_sig!((restart: jboolean, x: jfloat, y: jfloat, height: jfloat) -> void);
            let arguments = [
                restart.into(),
                caret[0].into(),
                caret[1].into(),
                caret[2].into(),
            ];
            env.call_method(this, jni_str!("updateField"), signature, &arguments)
                .map(drop)
        });
    }

    pub(super) fn copy(&self, text: &str) {
        self.with(|env, this| {
            let text = env.new_string(text)?;
            env.call_method(
                this,
                jni_str!("copy"),
                jni_sig!((text: JString) -> void),
                &[(&text).into()],
            )
            .map(drop)
        });
    }

    /// The answer comes as a call. False if there will be none.
    pub(super) fn paste(&self, request: i32) -> bool {
        self.with(|env, this| {
            env.call_method(
                this,
                jni_str!("paste"),
                jni_sig!((request: jint) -> void),
                &[request.into()],
            )
            .map(drop)
        })
        .is_some()
    }

    /// The class for more than text on the clipboard, and what it needs.
    pub(super) fn board(&self) -> Option<(Global<JClass<'static>>, Global<JObject<'static>>)> {
        self.with(|env, this| {
            let signature = jni_sig!(() -> java.lang.Class);
            let class = env.call_method(this, jni_str!("board"), signature, &[])?;
            let class = env.cast_local::<JClass>(class.l()?)?;
            Ok((env.new_global_ref(&class)?, env.new_global_ref(this)?))
        })
    }

    pub(super) fn open(&self, address: &str) -> bool {
        let opened = self.with(|env, this| {
            let address = env.new_string(address)?;
            let signature = jni_sig!((address: JString) -> jboolean);
            env.call_method(this, jni_str!("open"), signature, &[(&address).into()])?
                .z()
        });
        opened.unwrap_or(false)
    }

    /// What happens to it comes as calls. False if there will be none.
    pub(super) fn show_notification(&self, number: i32, new: &Notification) -> bool {
        self.part("Notes", |env, notes| {
            let title = env.new_string(&new.title)?;
            let text = env.new_string(&new.text)?;
            let actions = strings(env, &new.actions)?;
            let place = env.new_string(&new.place)?;
            let signature = jni_sig!(
                (number: jint, title: JString, text: JString, actions: [JString], place: JString) -> void
            );
            let arguments = [
                number.into(),
                (&title).into(),
                (&text).into(),
                (&actions).into(),
                (&place).into(),
            ];
            env.call_method(notes, jni_str!("show"), signature, &arguments)
                .map(drop)
        })
        .is_some()
    }

    /// The same for one at a time, in ms since 1970.
    pub(super) fn plan_notification(
        &self,
        number: i32,
        name: &str,
        time: i64,
        new: &Notification,
    ) -> bool {
        self.part("Notes", |env, notes| {
            let name = env.new_string(name)?;
            let title = env.new_string(&new.title)?;
            let text = env.new_string(&new.text)?;
            let signature = jni_sig!(
                (number: jint, name: JString, time: jlong, title: JString, text: JString, place: JString) -> void
            );
            let place = env.new_string(&new.place)?;
            let arguments = [
                number.into(),
                (&name).into(),
                time.into(),
                (&title).into(),
                (&text).into(),
                (&place).into(),
            ];
            env.call_method(notes, jni_str!("plan"), signature, &arguments)
                .map(drop)
        })
        .is_some()
    }

    pub(super) fn withdraw_planned(&self, name: &str) {
        self.part("Notes", |env, notes| {
            let name = env.new_string(name)?;
            env.call_method(
                notes,
                jni_str!("withdrawPlanned"),
                jni_sig!((name: JString) -> void),
                &[(&name).into()],
            )
            .map(drop)
        });
    }

    pub(super) fn withdraw_notification(&self, number: i32) {
        self.part("Notes", |env, notes| {
            env.call_method(
                notes,
                jni_str!("withdraw"),
                jni_sig!((number: jint) -> void),
                &[number.into()],
            )
            .map(drop)
        });
    }

    /// Shows a dialog for files. The answer comes as a call. False if there will be none.
    pub(super) fn choose(
        &self,
        request: i32,
        save: bool,
        many: bool,
        extensions: &[String],
        name: &str,
    ) -> bool {
        let chosen = self.with(|env, this| {
            let list = strings(env, extensions)?;
            let name = env.new_string(name)?;
            let signature = jni_sig!(
                (request: jint, save: jboolean, many: jboolean, extensions: [JString], name: JString) -> jboolean
            );
            let arguments = [request.into(), save.into(), many.into(), (&list).into(), (&name).into()];
            env.call_method(this, jni_str!("choose"), signature, &arguments)?.z()
        });
        chosen.unwrap_or(false)
    }

    /// Tells assistive programs what has changed.
    #[cfg(feature = "accessibility")]
    pub(super) fn raise(&self, events: accesskit_android::QueuedEvents) {
        self.with(|env, this| {
            let signature = jni_sig!(() -> android.view.View);
            let host = env
                .call_method(this, jni_str!("host"), signature, &[])?
                .l()?;
            events.raise(env, &host)
        });
    }
}

pub(super) fn strings<'local>(
    env: &mut Env<'local>,
    from: &[String],
) -> Result<JObjectArray<'local, JString<'local>>> {
    let none = JString::null();
    let list = JObjectArray::<JString>::new(env, from.len(), &none)?;
    for (i, string) in from.iter().enumerate() {
        let string = env.new_string(string)?;
        list.set_element(env, i, &string)?;
        env.delete_local_ref(string);
    }
    Ok(list)
}
