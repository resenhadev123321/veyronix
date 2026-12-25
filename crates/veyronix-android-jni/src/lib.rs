use jni::objects::{JByteArray, JClass};
use jni::sys::{jint, jstring};
use jni::JNIEnv;
use std::sync::Mutex;
use veyronix_media::FrameEncoder;
use veyronix_proto::NodeIdentity;

static ENCODER: Mutex<Option<FrameEncoder>> = Mutex::new(None);

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_generateNodeId<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    let id = NodeIdentity::generate();
    env.new_string(id.formatted_id())
        .expect("failed to allocate jstring")
        .into_raw()
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_encodeRgbaFrame<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    width: jint,
    height: jint,
    rgba: JByteArray<'local>,
) -> JByteArray<'local> {
    let bytes = env.convert_byte_array(rgba).unwrap_or_default();
    let mut guard = ENCODER.lock().unwrap();
    let enc = guard.get_or_insert_with(|| FrameEncoder::new(3));
    let payload = match enc.encode(width as u32, height as u32, &bytes) {
        Ok((_, data)) => data,
        Err(_) => Vec::new(),
    };
    env.byte_array_from_slice(&payload)
        .expect("failed to allocate JByteArray")
}
