package com.veyronix.app

import androidx.compose.ui.graphics.Color

object VeyronixColors {
    val BgSidebar = Color(0xFF0B0E14)
    val BgMain = Color(0xFF0D1017)
    val BgCard = Color(0xFF12161F)
    val BgCardInner = Color(0xFF171C28)
    val BgInput = Color(0xFF0E121A)
    val BorderSubtle = Color(0xFF1F2636)
    val BorderInput = Color(0xFF273044)
    val AccentBlue = Color(0xFF2E74FF)
    val AccentBlueText = Color(0xFF4E91FF)
    val AccentIndigo = Color(0xFF6366F1)
    val NavActiveBg = Color(0xFF16233E)
    val TextPrimary = Color(0xFFF2F5FA)
    val TextSecondary = Color(0xFF8E98AC)
    val TextMuted = Color(0xFF5F697D)
    val StatusOnline = Color(0xFF22C55E)
    val StatusOffline = Color(0xFF6B7280)
    val DangerRed = Color(0xFFC82A34)
}

enum class MobileTab(val label: String) {
    Inicio("Início"),
    Recentes("Recentes"),
    Contatos("Contatos"),
    Config("Config"),
    Sobre("Sobre"),
}

data class SessionPermissionsUi(
    val allowControl: Boolean = true,
    val allowAudio: Boolean = true,
    val allowClipboard: Boolean = true,
    val allowWindowMgmt: Boolean = true,
    val allowFileTransfer: Boolean = true,
)

data class RecentDevice(
    val name: String,
    val target: String,
    val veyronixId: String,
    val platform: String,
    val online: Boolean,
)

data class ContactItem(
    val id: Long,
    val name: String,
    val target: String,
    val tag: String,
    val notes: String,
    val online: Boolean = false,
    val trustedAutoAccept: Boolean = false,
)

data class IncomingRequestUi(
    val deviceName: String,
    val remoteIp: String,
    val veyronixId: String,
    val platform: String,
    val permissions: SessionPermissionsUi = SessionPermissionsUi(),
)

enum class AccessDecision {
    ADMIN,
    NORMAL,
    DENY,
}
