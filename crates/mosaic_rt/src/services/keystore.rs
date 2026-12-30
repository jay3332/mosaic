//! Android's keystore: a key that never leaves it, and a file in the folder that isn't copied to other devices. There is no Java of ours for this,
//! so that programs without secrets have none.
//!
//! <https://developer.android.com/reference/android/security/keystore/KeyGenParameterSpec> has this as its example for AES.

use jni::errors::Result;
use jni::objects::{JByteArray, JObject, JString};
use jni::{Env, jni_sig, jni_str};
use mosaic_secrets::{Seal, SealProblem, SealedFile, Told, Vault};

use super::android::java;

pub(super) fn vault() -> Vault {
    Vault::with(|| match folder() {
        Some(folder) => {
            let file = SealedFile::new(folder.as_ref(), Keystore);
            Box::new(move |name, ask| file.ask(name, ask))
        }
        None => Box::new(|_, _| Told::Failed("there is no folder for the files of the app".into())),
    })
}

fn folder() -> Option<String> {
    java(|env, services| {
        let app = env
            .get_static_field(services, jni_str!("app"), jni_sig!(android.app.Application))?
            .l()?;
        let folder = env
            .call_method(
                &app,
                jni_str!("getNoBackupFilesDir"),
                jni_sig!(() -> java.io.File),
                &[],
            )?
            .l()?;
        let path = env
            .call_method(&folder, jni_str!("getPath"), jni_sig!(() -> JString), &[])?
            .l()?;
        env.cast_local::<JString>(path)?.try_to_string(env)
    })
}

struct Keystore;

/// What the file begins with is as long as this byte says, and new for each time.
impl Seal for Keystore {
    fn seal(&self, plain: &[u8]) -> std::result::Result<Vec<u8>, SealProblem> {
        java(|env, _| {
            let key = match key(env)? {
                key if key.is_null() => new_key(env)?,
                key => key,
            };
            let cipher = cipher(env)?;
            const ENCRYPT: i32 = 1;
            env.call_method(
                &cipher,
                jni_str!("init"),
                jni_sig!((mode: jint, key: java.security.Key) -> void),
                &[ENCRYPT.into(), (&key).into()],
            )?;
            let start = env
                .call_method(&cipher, jni_str!("getIV"), jni_sig!(() -> [jbyte]), &[])?
                .l()?;
            let start = env.cast_local::<JByteArray>(start)?;
            let start = env.convert_byte_array(start)?;
            let sealed = finish(env, &cipher, plain)?;
            let mut out = vec![start.len() as u8];
            out.extend(start);
            out.extend(sealed);
            Ok(out)
        })
        .ok_or_else(|| SealProblem::Failed("the keystore can't encrypt".into()))
    }

    fn open(&self, sealed: &[u8]) -> std::result::Result<Vec<u8>, SealProblem> {
        let parts = sealed
            .split_first()
            .and_then(|(length, rest)| rest.split_at_checked(usize::from(*length)));
        let Some((start, sealed)) = parts else {
            return Err(SealProblem::Failed(
                "the file with the secrets is broken".into(),
            ));
        };
        java(|env, _| {
            let key = key(env)?;
            if key.is_null() {
                return Ok(None);
            }
            let cipher = cipher(env)?;
            const BITS: i32 = 128;
            let start = env.byte_array_from_slice(start)?;
            let how = env.new_object(
                jni_str!("javax/crypto/spec/GCMParameterSpec"),
                jni_sig!((bits: jint, start: [jbyte]) -> void),
                &[BITS.into(), (&start).into()],
            )?;
            const DECRYPT: i32 = 2;
            env.call_method(
                &cipher,
                jni_str!("init"),
                jni_sig!((mode: jint, key: java.security.Key, how: java.security.spec.AlgorithmParameterSpec) -> void),
                &[DECRYPT.into(), (&key).into(), (&how).into()],
            )?;
            finish(env, &cipher, sealed).map(Some)
        })
        .ok_or_else(|| SealProblem::Failed("the keystore can't decrypt".into()))?
        .ok_or_else(|| SealProblem::Failed("the key of the device is gone".into()))
    }
}

/// The name of the key. Other apps have keystores of their own.
const KEY: &str = "mosaic.secrets";
const STORE: &str = "AndroidKeyStore";

/// The key, or null if there is none.
fn key<'a>(env: &mut Env<'a>) -> Result<JObject<'a>> {
    let store = env.new_string(STORE)?;
    let store = env
        .call_static_method(
            jni_str!("java/security/KeyStore"),
            jni_str!("getInstance"),
            jni_sig!((kind: JString) -> java.security.KeyStore),
            &[(&store).into()],
        )?
        .l()?;
    env.call_method(
        &store,
        jni_str!("load"),
        jni_sig!((from: java.security.KeyStore::LoadStoreParameter) -> void),
        &[(&JObject::null()).into()],
    )?;
    let name = env.new_string(KEY)?;
    env.call_method(
        &store,
        jni_str!("getKey"),
        jni_sig!((name: JString, password: [jchar]) -> java.security.Key),
        &[(&name).into(), (&JObject::null()).into()],
    )?
    .l()
}

fn new_key<'a>(env: &mut Env<'a>) -> Result<JObject<'a>> {
    const FOR_BOTH: i32 = 1 | 2;
    const BITS: i32 = 256;
    let name = env.new_string(KEY)?;
    let builder = env.new_object(
        jni_str!("android/security/keystore/KeyGenParameterSpec$Builder"),
        jni_sig!((name: JString, purposes: jint) -> void),
        &[(&name).into(), FOR_BOTH.into()],
    )?;
    let modes = one(env, "GCM")?;
    env.call_method(
        &builder,
        jni_str!("setBlockModes"),
        jni_sig!((modes: [JString]) -> android.security.keystore.KeyGenParameterSpec::Builder),
        &[(&modes).into()],
    )?;
    let paddings = one(env, "NoPadding")?;
    env.call_method(
        &builder,
        jni_str!("setEncryptionPaddings"),
        jni_sig!((paddings: [JString]) -> android.security.keystore.KeyGenParameterSpec::Builder),
        &[(&paddings).into()],
    )?;
    env.call_method(
        &builder,
        jni_str!("setKeySize"),
        jni_sig!((bits: jint) -> android.security.keystore.KeyGenParameterSpec::Builder),
        &[BITS.into()],
    )?;
    let how = env
        .call_method(
            &builder,
            jni_str!("build"),
            jni_sig!(() -> android.security.keystore.KeyGenParameterSpec),
            &[],
        )?
        .l()?;
    let (kind, store) = (env.new_string("AES")?, env.new_string(STORE)?);
    let maker = env
        .call_static_method(
            jni_str!("javax/crypto/KeyGenerator"),
            jni_str!("getInstance"),
            jni_sig!((kind: JString, store: JString) -> javax.crypto.KeyGenerator),
            &[(&kind).into(), (&store).into()],
        )?
        .l()?;
    env.call_method(
        &maker,
        jni_str!("init"),
        jni_sig!((how: java.security.spec.AlgorithmParameterSpec) -> void),
        &[(&how).into()],
    )?;
    env.call_method(
        &maker,
        jni_str!("generateKey"),
        jni_sig!(() -> javax.crypto.SecretKey),
        &[],
    )?
    .l()
}

fn cipher<'a>(env: &mut Env<'a>) -> Result<JObject<'a>> {
    let name = env.new_string("AES/GCM/NoPadding")?;
    env.call_static_method(
        jni_str!("javax/crypto/Cipher"),
        jni_str!("getInstance"),
        jni_sig!((name: JString) -> javax.crypto.Cipher),
        &[(&name).into()],
    )?
    .l()
}

fn finish(env: &mut Env, cipher: &JObject, bytes: &[u8]) -> Result<Vec<u8>> {
    let bytes = env.byte_array_from_slice(bytes)?;
    let made = env
        .call_method(
            cipher,
            jni_str!("doFinal"),
            jni_sig!((bytes: [jbyte]) -> [jbyte]),
            &[(&bytes).into()],
        )?
        .l()?;
    let made = env.cast_local::<JByteArray>(made)?;
    env.convert_byte_array(made)
}

/// An array with one text.
fn one<'a>(env: &mut Env<'a>, text: &str) -> Result<JObject<'a>> {
    let list = env.new_object_array(1, jni_str!("java/lang/String"), JObject::null())?;
    let text = env.new_string(text)?;
    list.set_element(env, 0, &text)?;
    Ok(list.into())
}
