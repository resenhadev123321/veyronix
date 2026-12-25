package com.veyronix.app

object VeyronixNative {
    init {
        System.loadLibrary("veyronix_android_jni")
    }

    external fun generateNodeId(): String
    external fun encodeRgbaFrame(width: Int, height: Int, rgba: ByteArray): ByteArray
}
