package com.veyronix.app

object VeyronixNative {
    init {
        System.loadLibrary("veyronix_android_jni")
    }

    external fun initNode(filesDir: String): String
    external fun generateNodeId(): String
    external fun getDiscoveredPeersJson(): String
    external fun connectToPeer(target: String, deviceName: String, relayAddr: String, password: String)
    external fun pollSessionStatusJson(): String
    external fun takeLatestFrameArgb(): IntArray
    external fun sendMouseMove(normX: Float, normY: Float)
    external fun sendMouseClick(button: Int, pressed: Boolean)
    external fun sendMouseScroll(deltaX: Int, deltaY: Int)
    external fun sendKey(keyName: String, pressed: Boolean)
    external fun sendText(text: String)
    external fun sendClipboardText(text: String)
    external fun disconnectSession()
    external fun encodeRgbaFrame(width: Int, height: Int, rgba: ByteArray): ByteArray
}
