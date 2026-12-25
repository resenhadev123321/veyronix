package com.veyronix.app

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Bitmap
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

class MainActivity : ComponentActivity() {
    private var multicastLock: WifiManager.MulticastLock? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        runCatching {
            val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            multicastLock = wifi?.createMulticastLock("veyronix_lan")?.apply {
                setReferenceCounted(true)
                acquire()
            }
        }
        val nodeId = runCatching { VeyronixNative.initNode(filesDir.absolutePath) }
            .getOrElse { VeyronixNative.generateNodeId() }
        setContent {
            MaterialTheme(colorScheme = VeyronixDarkColorScheme) {
                VeyronixMobileApp(nodeId = nodeId)
            }
        }
    }

    override fun onDestroy() {
        runCatching { multicastLock?.release() }
        super.onDestroy()
    }
}

private fun saveContacts(context: Context, list: List<ContactItem>) {
    val arr = JSONArray()
    list.forEach { c ->
        arr.put(JSONObject().apply {
            put("id", c.id)
            put("name", c.name)
            put("target", c.target)
            put("tag", c.tag)
            put("notes", c.notes)
            put("trustedAutoAccept", c.trustedAutoAccept)
        })
    }
    context.getSharedPreferences("veyronix_prefs", Context.MODE_PRIVATE)
        .edit().putString("contacts", arr.toString()).apply()
}

private fun loadContacts(context: Context): List<ContactItem> {
    val raw = context.getSharedPreferences("veyronix_prefs", Context.MODE_PRIVATE)
        .getString("contacts", null) ?: return emptyList()
    return runCatching {
        val arr = JSONArray(raw)
        List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            ContactItem(
                id = o.optLong("id", i.toLong()),
                name = o.optString("name"),
                target = o.optString("target"),
                tag = o.optString("tag"),
                notes = o.optString("notes"),
                online = false,
                trustedAutoAccept = o.optBoolean("trustedAutoAccept", false),
            )
        }
    }.getOrDefault(emptyList())
}

private fun saveRecents(context: Context, list: List<RecentDevice>) {
    val arr = JSONArray()
    list.forEach { r ->
        arr.put(JSONObject().apply {
            put("name", r.name)
            put("target", r.target)
            put("veyronixId", r.veyronixId)
            put("platform", r.platform)
        })
    }
    context.getSharedPreferences("veyronix_prefs", Context.MODE_PRIVATE)
        .edit().putString("recents", arr.toString()).apply()
}

private fun loadRecents(context: Context): List<RecentDevice> {
    val raw = context.getSharedPreferences("veyronix_prefs", Context.MODE_PRIVATE)
        .getString("recents", null) ?: return emptyList()
    return runCatching {
        val arr = JSONArray(raw)
        List(arr.length()) { i ->
            val o = arr.getJSONObject(i)
            RecentDevice(
                name = o.optString("name"),
                target = o.optString("target"),
                veyronixId = o.optString("veyronixId"),
                platform = o.optString("platform", "desktop"),
                online = false,
            )
        }
    }.getOrDefault(emptyList())
}

private fun savePerms(context: Context, p: SessionPermissionsUi) {
    context.getSharedPreferences("veyronix_prefs", Context.MODE_PRIVATE).edit()
        .putBoolean("perm_control", p.allowControl)
        .putBoolean("perm_audio", p.allowAudio)
        .putBoolean("perm_clipboard", p.allowClipboard)
        .putBoolean("perm_window", p.allowWindowMgmt)
        .putBoolean("perm_files", p.allowFileTransfer)
        .apply()
}

private fun loadPerms(context: Context): SessionPermissionsUi {
    val sp = context.getSharedPreferences("veyronix_prefs", Context.MODE_PRIVATE)
    return SessionPermissionsUi(
        allowControl = sp.getBoolean("perm_control", true),
        allowAudio = sp.getBoolean("perm_audio", true),
        allowClipboard = sp.getBoolean("perm_clipboard", true),
        allowWindowMgmt = sp.getBoolean("perm_window", true),
        allowFileTransfer = sp.getBoolean("perm_files", true),
    )
}

@Composable
fun VeyronixMobileApp(nodeId: String) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("veyronix_prefs", Context.MODE_PRIVATE) }
    var activeTab by remember { mutableStateOf(MobileTab.Inicio) }
    var remoteInput by remember { mutableStateOf("") }
    var connectPassword by remember { mutableStateOf("") }
    var showPasswordField by remember { mutableStateOf(false) }
    var revealPassword by remember { mutableStateOf(false) }
    var statusText by remember { mutableStateOf("Pronto para conectar · E2E ChaCha20-Poly1305") }
    var sessionState by remember { mutableStateOf("idle") }
    var activePeerName by remember { mutableStateOf("") }
    var activeAccessLevel by remember { mutableStateOf("") }
    var activeFps by remember { mutableStateOf(0f) }
    var remoteBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var showSecurityDialog by remember { mutableStateOf(false) }

    val scope = rememberCoroutineScope()
    val appVersion = remember { GitHubUpdater.currentVersion(context) }
    var availableRelease by remember { mutableStateOf<AndroidReleaseInfo?>(null) }
    var updateStatusMsg by remember { mutableStateOf<String?>(null) }
    var isCheckingUpdate by remember { mutableStateOf(false) }
    var downloadProgress by remember { mutableStateOf<Int?>(null) }

    LaunchedEffect(Unit) {
        GitHubUpdater.checkLatestRelease(appVersion).onSuccess { rel ->
            if (rel != null) availableRelease = rel
        }
    }

    var defaultPerms by remember { mutableStateOf(loadPerms(context)) }
    var deviceName by remember {
        mutableStateOf(prefs.getString("deviceName", null) ?: (android.os.Build.MODEL ?: "ANDROID-VEYRONIX"))
    }
    var listenPort by remember { mutableStateOf(prefs.getString("listenPort", "7070") ?: "7070") }
    var relayAddr by remember { mutableStateOf(prefs.getString("relayAddr", "") ?: "") }
    var copiedBadge by remember { mutableStateOf(false) }

    LaunchedEffect(copiedBadge) {
        if (copiedBadge) {
            delay(2000L)
            copiedBadge = false
        }
    }

    val discoveredPeers = remember { mutableStateListOf<RecentDevice>() }
    val recents = remember { mutableStateListOf<RecentDevice>().apply { addAll(loadRecents(context)) } }
    val contacts = remember { mutableStateListOf<ContactItem>().apply { addAll(loadContacts(context)) } }

    // Poll real Rust network state, LAN discovery, and decoded remote frames
    LaunchedEffect(Unit) {
        var tick = 0
        while (true) {
            runCatching {
                val st = JSONObject(VeyronixNative.pollSessionStatusJson())
                val newState = st.optString("state", "idle")
                sessionState = newState
                statusText = st.optString("message", statusText)
                activePeerName = st.optString("peer_name", "")
                activeAccessLevel = st.optString("access_level", "")
                activeFps = st.optDouble("fps", 0.0).toFloat()

                if (newState == "connected") {
                    val packed = VeyronixNative.takeLatestFrameArgb()
                    if (packed.size > 2) {
                        val w = packed[0]
                        val h = packed[1]
                        if (w > 0 && h > 0 && packed.size >= 2 + w * h) {
                            val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
                            bmp.setPixels(packed, 2, w, 0, 0, w, h)
                            remoteBitmap = bmp
                        }
                    }
                } else {
                    remoteBitmap = null
                }

                if (tick % 8 == 0) {
                    val arr = JSONArray(VeyronixNative.getDiscoveredPeersJson())
                    val next = mutableListOf<RecentDevice>()
                    for (i in 0 until arr.length()) {
                        val o = arr.getJSONObject(i)
                        next.add(
                            RecentDevice(
                                name = o.optString("device_name"),
                                target = o.optString("addr"),
                                veyronixId = o.optString("veyronix_id"),
                                platform = o.optString("platform", "desktop"),
                                online = true,
                            )
                        )
                    }
                    discoveredPeers.clear()
                    discoveredPeers.addAll(next)
                }
            }
            tick++
            delay(if (sessionState == "connected") 33L else 200L)
        }
    }

    val startRealConnect: (String, String) -> Unit = { rawTarget, label ->
        val trimmed = rawTarget.trim()
        if (trimmed.isNotEmpty()) {
            val matchedPeer = discoveredPeers.firstOrNull {
                it.veyronixId == trimmed.replace(" ", "") || it.target == trimmed || it.name.equals(trimmed, true)
            }
            val finalTarget = matchedPeer?.target ?: trimmed
            val displayName = matchedPeer?.name ?: label.ifBlank { finalTarget }
            val devId = matchedPeer?.veyronixId ?: trimmed
            val plat = matchedPeer?.platform ?: "desktop"

            statusText = "Enviando solicitação para $finalTarget..."
            VeyronixNative.connectToPeer(finalTarget, deviceName, relayAddr, connectPassword)

            recents.removeAll { it.target == finalTarget }
            recents.add(0, RecentDevice(displayName, finalTarget, devId, plat, matchedPeer != null))
            saveRecents(context, recents)
        }
    }

    if (sessionState == "connected") {
        MobileActiveSessionScreen(
            peerName = activePeerName.ifBlank { "Computador Remoto" },
            accessLevel = activeAccessLevel,
            fps = activeFps,
            bitmap = remoteBitmap,
            onDisconnect = {
                VeyronixNative.disconnectSession()
                remoteBitmap = null
            }
        )
        return
    }

    Scaffold(
        containerColor = VeyronixColors.BgMain,
        topBar = {
            Surface(
                color = VeyronixColors.BgSidebar,
                shadowElevation = 2.dp,
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .statusBarsPadding()
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Image(
                        painter = painterResource(R.drawable.veyronix_logo_light),
                        contentDescription = "Veyronix Logo",
                        modifier = Modifier.size(34.dp)
                    )
                    Spacer(Modifier.width(10.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            "Veyronix",
                            color = VeyronixColors.TextPrimary,
                            fontSize = 18.sp,
                            fontWeight = FontWeight.Bold
                        )
                        Text(
                            "Conecte. Controle. Faça mais.",
                            color = VeyronixColors.TextMuted,
                            fontSize = 10.sp
                        )
                    }
                    Surface(
                        color = VeyronixColors.BgCard,
                        shape = RoundedCornerShape(20.dp),
                        border = BorderStroke(1.dp, VeyronixColors.BorderSubtle)
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp)
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .background(VeyronixColors.StatusOnline, CircleShape)
                            )
                            Spacer(Modifier.width(6.dp))
                            Text(
                                "Online",
                                color = VeyronixColors.TextPrimary,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold
                            )
                        }
                    }
                    Spacer(Modifier.width(8.dp))
                    IconButton(onClick = { activeTab = MobileTab.Config }) {
                        Icon(
                            painter = painterResource(R.drawable.ic_lets_setting_light),
                            contentDescription = "Configurações",
                            tint = VeyronixColors.TextSecondary,
                            modifier = Modifier.size(22.dp)
                        )
                    }
                }
            }
        },
        bottomBar = {
            Surface(
                color = VeyronixColors.BgSidebar,
                border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .navigationBarsPadding()
                        .padding(vertical = 8.dp, horizontal = 6.dp),
                    horizontalArrangement = Arrangement.SpaceAround
                ) {
                    MobileTab.entries.forEach { tab ->
                        val selected = activeTab == tab
                        val iconRes = when (tab) {
                            MobileTab.Inicio -> if (selected) R.drawable.ic_lets_home_fill else R.drawable.ic_lets_home_light
                            MobileTab.Recentes -> R.drawable.ic_lets_time_light
                            MobileTab.Contatos -> R.drawable.ic_lets_group_light
                            MobileTab.Config -> R.drawable.ic_lets_setting_light
                            MobileTab.Sobre -> R.drawable.ic_lets_info_light
                        }
                        val tint = if (selected) VeyronixColors.AccentBlueText else VeyronixColors.TextSecondary
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            modifier = Modifier
                                .background(
                                    if (selected) VeyronixColors.NavActiveBg else Color.Transparent,
                                    RoundedCornerShape(10.dp)
                                )
                                .clickable { activeTab = tab }
                                .padding(horizontal = 12.dp, vertical = 6.dp)
                        ) {
                            Icon(
                                painter = painterResource(iconRes),
                                contentDescription = tab.label,
                                tint = tint,
                                modifier = Modifier.size(20.dp)
                            )
                            Spacer(Modifier.height(2.dp))
                            Text(
                                tab.label,
                                color = tint,
                                fontSize = 10.sp,
                                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal
                            )
                        }
                    }
                }
            }
        }
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
        ) {
            Image(
                painter = painterResource(R.drawable.veyronix_bg_minimal),
                contentDescription = null,
                contentScale = androidx.compose.ui.layout.ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
            AnimatedContent(
                targetState = activeTab,
                transitionSpec = {
                    fadeIn(animationSpec = tween(200)) togetherWith fadeOut(animationSpec = tween(150))
                },
                label = "veyronix_tab_transition"
            ) { tab ->
            when (tab) {
                MobileTab.Inicio -> MobileHomeScreen(
                    nodeId = nodeId,
                    copiedBadge = copiedBadge,
                    onCopyId = {
                        val cb = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                        cb.setPrimaryClip(ClipData.newPlainText("Veyronix ID", nodeId.replace(" ", "")))
                        copiedBadge = true
                    },
                    remoteInput = remoteInput,
                    onRemoteInputChange = { remoteInput = it },
                    connectPassword = connectPassword,
                    onConnectPasswordChange = { connectPassword = it },
                    showPasswordField = showPasswordField,
                    onTogglePasswordField = { showPasswordField = !showPasswordField },
                    revealPassword = revealPassword,
                    onToggleRevealPassword = { revealPassword = !revealPassword },
                    onConnect = { target -> startRealConnect(target, target) },
                    discoveredPeers = discoveredPeers,
                    recents = recents,
                    sessionState = sessionState,
                    statusText = statusText,
                    onSaveRecentToContact = { r ->
                        contacts.add(
                            ContactItem(
                                id = System.currentTimeMillis(),
                                name = r.name,
                                target = r.target,
                                tag = "Recente",
                                notes = "",
                                online = r.online
                            )
                        )
                        saveContacts(context, contacts)
                        statusText = "${r.name} salvo nos Contatos."
                    },
                    onRemoveRecent = { r ->
                        recents.removeAll { it.target == r.target }
                        saveRecents(context, recents)
                    },
                    onOpenAllRecents = { activeTab = MobileTab.Recentes },
                    onOpenSecurity = { showSecurityDialog = true },
                )
                MobileTab.Recentes -> MobileRecentsScreen(
                    discoveredPeers = discoveredPeers,
                    recents = recents,
                    onConnect = { startRealConnect(it.target, it.name) },
                    onSaveContact = { r ->
                        contacts.add(
                            ContactItem(
                                id = System.currentTimeMillis(),
                                name = r.name,
                                target = r.target,
                                tag = "Recente",
                                notes = "",
                                online = r.online
                            )
                        )
                        saveContacts(context, contacts)
                        statusText = "${r.name} salvo nos Contatos."
                    },
                    onRemove = {
                        recents.remove(it)
                        saveRecents(context, recents)
                    }
                )
                MobileTab.Contatos -> MobileContactsScreen(
                    contacts = contacts,
                    onAdd = { name, target, tag, autoAccept ->
                        contacts.add(
                            ContactItem(
                                id = System.currentTimeMillis(),
                                name = name,
                                target = target,
                                tag = tag,
                                notes = "",
                                trustedAutoAccept = autoAccept
                            )
                        )
                        saveContacts(context, contacts)
                    },
                    onToggleAutoAccept = { c ->
                        val idx = contacts.indexOfFirst { it.id == c.id }
                        if (idx >= 0) {
                            contacts[idx] = c.copy(trustedAutoAccept = !c.trustedAutoAccept)
                            saveContacts(context, contacts)
                        }
                    },
                    onConnect = { startRealConnect(it.target, it.name) },
                    onDelete = {
                        contacts.remove(it)
                        saveContacts(context, contacts)
                    }
                )
                MobileTab.Config -> MobileSettingsScreen(
                    nodeId = nodeId,
                    deviceName = deviceName,
                    onDeviceNameChange = { deviceName = it },
                    listenPort = listenPort,
                    onListenPortChange = { listenPort = it },
                    relayAddr = relayAddr,
                    onRelayAddrChange = { relayAddr = it },
                    perms = defaultPerms,
                    onPermsChange = {
                        defaultPerms = it
                        savePerms(context, it)
                    },
                    onSaved = {
                        prefs.edit()
                            .putString("deviceName", deviceName.trim().ifEmpty { "ANDROID-VEYRONIX" })
                            .putString("listenPort", listenPort.trim().ifEmpty { "7070" })
                            .putString("relayAddr", relayAddr.trim())
                            .apply()
                        savePerms(context, defaultPerms)
                        statusText = "Configurações salvas com sucesso."
                    }
                )
                MobileTab.Sobre -> MobileAboutScreen(
                    appVersion = appVersion,
                    isCheckingUpdate = isCheckingUpdate,
                    downloadProgress = downloadProgress,
                    updateStatusMsg = updateStatusMsg,
                    availableRelease = availableRelease,
                    onCheckUpdates = {
                        if (!isCheckingUpdate && downloadProgress == null) {
                            isCheckingUpdate = true
                            updateStatusMsg = "Verificando no GitHub..."
                            scope.launch {
                                GitHubUpdater.checkLatestRelease(appVersion)
                                    .onSuccess { rel ->
                                        if (rel != null) {
                                            availableRelease = rel
                                            updateStatusMsg = "Nova versão encontrada: ${rel.tag}"
                                        } else {
                                            updateStatusMsg = "Você já está na versão mais recente (v$appVersion)."
                                        }
                                    }
                                    .onFailure { err ->
                                        updateStatusMsg = "Erro: ${err.message}"
                                    }
                                isCheckingUpdate = false
                            }
                        }
                    },
                    onInstallUpdate = { rel ->
                        if (downloadProgress == null) {
                            downloadProgress = 0
                            scope.launch {
                                GitHubUpdater.downloadAndInstallApk(context, rel.downloadUrl) { pct ->
                                    downloadProgress = pct
                                }.onFailure { err ->
                                    updateStatusMsg = "Erro no download: ${err.message}"
                                }
                                downloadProgress = null
                            }
                        }
                    },
                )
            }
            }
        }
    }

    if (sessionState == "connecting") {
        AlertDialog(
            onDismissRequest = { VeyronixNative.disconnectSession() },
            containerColor = VeyronixColors.BgCard,
            title = {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(
                        color = VeyronixColors.AccentBlueText,
                        strokeWidth = 2.5.dp,
                        modifier = Modifier.size(20.dp)
                    )
                    Spacer(Modifier.width(10.dp))
                    Text("Estabelecendo conexão", color = VeyronixColors.TextPrimary, fontSize = 16.sp)
                }
            },
            text = {
                Text(statusText, color = VeyronixColors.TextSecondary, fontSize = 13.sp)
            },
            confirmButton = {
                Button(
                    onClick = { VeyronixNative.disconnectSession() },
                    colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.DangerRed)
                ) {
                    Text("Cancelar", color = Color.White)
                }
            }
        )
    }

    availableRelease?.let { rel ->
        AlertDialog(
            onDismissRequest = { if (downloadProgress == null) availableRelease = null },
            containerColor = VeyronixColors.BgCard,
            title = {
                Text("Atualização disponível (${rel.tag})", color = VeyronixColors.TextPrimary, fontSize = 16.sp)
            },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        "Uma nova versão do Veyronix foi publicada no GitHub.",
                        color = VeyronixColors.TextSecondary,
                        fontSize = 13.sp
                    )
                    downloadProgress?.let { pct ->
                        LinearProgressIndicator(
                            progress = { pct / 100f },
                            color = VeyronixColors.AccentBlue,
                            modifier = Modifier.fillMaxWidth()
                        )
                        Text("Baixando APK... $pct%", color = VeyronixColors.AccentBlueText, fontSize = 12.sp)
                    }
                }
            },
            confirmButton = {
                Button(
                    enabled = downloadProgress == null,
                    onClick = {
                        downloadProgress = 0
                        scope.launch {
                            GitHubUpdater.downloadAndInstallApk(context, rel.downloadUrl) { pct ->
                                downloadProgress = pct
                            }.onFailure { err ->
                                updateStatusMsg = "Erro ao baixar atualização: ${err.message}"
                            }
                            downloadProgress = null
                            availableRelease = null
                        }
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue)
                ) {
                    Text(if (downloadProgress == null) "Atualizar agora" else "Baixando...", color = Color.White)
                }
            },
            dismissButton = {
                if (downloadProgress == null) {
                    TextButton(onClick = { availableRelease = null }) {
                        Text("Depois", color = VeyronixColors.TextSecondary)
                    }
                }
            }
        )
    }

    if (showSecurityDialog) {
        AlertDialog(
            onDismissRequest = { showSecurityDialog = false },
            containerColor = VeyronixColors.BgCard,
            title = {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(
                        painter = painterResource(R.drawable.ic_lets_shield_fill),
                        contentDescription = null,
                        tint = VeyronixColors.AccentBlueText,
                        modifier = Modifier.size(22.dp)
                    )
                    Spacer(Modifier.width(8.dp))
                    Text("Segurança de Ponta a Ponta", color = VeyronixColors.TextPrimary, fontSize = 16.sp)
                }
            },
            text = {
                Text(
                    "• Identidade assinada com Ed25519\n" +
                    "• Troca efêmera X25519 (Forward Secrecy)\n" +
                    "• Criptografia ChaCha20-Poly1305 AEAD\n" +
                    "• Senhas protegidas com Argon2id",
                    color = VeyronixColors.TextSecondary,
                    fontSize = 13.sp
                )
            },
            confirmButton = {
                Button(
                    onClick = { showSecurityDialog = false },
                    colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue)
                ) {
                    Text("Entendi", color = Color.White)
                }
            }
        )
    }
}

private fun setImmersiveFullscreen(activity: Activity?, enabled: Boolean) {
    val window = activity?.window ?: return
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        val controller = window.insetsController ?: return
        if (enabled) {
            controller.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
            controller.systemBarsBehavior =
                WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        } else {
            controller.show(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
        }
    } else {
        @Suppress("DEPRECATION")
        window.decorView.systemUiVisibility = if (enabled) {
            (View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                    or View.SYSTEM_UI_FLAG_FULLSCREEN
                    or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                    or View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                    or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION)
        } else {
            View.SYSTEM_UI_FLAG_VISIBLE
        }
    }
}

private const val KB_SENTINEL = " "

@Composable
private fun MobileActiveSessionScreen(
    peerName: String,
    accessLevel: String,
    fps: Float,
    bitmap: Bitmap?,
    onDisconnect: () -> Unit,
) {
    val context = LocalContext.current
    val activity = remember(context) { context as? Activity }
    val kbFocusRequester = remember { FocusRequester() }
    var viewSize by remember { mutableStateOf(IntSize.Zero) }
    var showKeyboardBar by remember { mutableStateOf(false) }
    var keyboardField by remember {
        mutableStateOf(TextFieldValue(KB_SENTINEL, TextRange(KB_SENTINEL.length)))
    }
    var lastNormX by remember { mutableStateOf(0.5f) }
    var lastNormY by remember { mutableStateOf(0.5f) }
    var isFullscreen by remember { mutableStateOf(false) }
    var zoomScale by remember { mutableStateOf(1f) }
    var panOffset by remember { mutableStateOf(Offset.Zero) }

    LaunchedEffect(showKeyboardBar) {
        if (showKeyboardBar) {
            keyboardField = TextFieldValue(KB_SENTINEL, TextRange(KB_SENTINEL.length))
            delay(80L)
            runCatching { kbFocusRequester.requestFocus() }
        }
    }

    DisposableEffect(isFullscreen) {
        setImmersiveFullscreen(activity, isFullscreen)
        onDispose {
            setImmersiveFullscreen(activity, false)
        }
    }

    fun clampPan(pan: Offset, scale: Float): Offset {
        if (scale <= 1.01f || viewSize.width <= 0 || viewSize.height <= 0) return Offset.Zero
        val maxX = (viewSize.width * (scale - 1f)) / 2f
        val maxY = (viewSize.height * (scale - 1f)) / 2f
        return Offset(pan.x.coerceIn(-maxX, maxX), pan.y.coerceIn(-maxY, maxY))
    }

    fun setZoom(newScale: Float) {
        val clamped = newScale.coerceIn(1f, 4f)
        zoomScale = clamped
        panOffset = clampPan(panOffset, clamped)
    }

    fun mapOffsetToNorm(x: Float, y: Float): Pair<Float, Float> {
        val vw = viewSize.width.toFloat()
        val vh = viewSize.height.toFloat()
        if (vw <= 0f || vh <= 0f) return Pair(0.5f, 0.5f)
        // Undo graphicsLayer scale (centered at vw/2, vh/2) + translation (panOffset)
        val cx = vw / 2f
        val cy = vh / 2f
        val unscaledX = ((x - panOffset.x - cx) / zoomScale) + cx
        val unscaledY = ((y - panOffset.y - cy) / zoomScale) + cy

        val bmp = bitmap
        if (bmp != null && bmp.width > 0 && bmp.height > 0) {
            val scale = minOf(vw / bmp.width.toFloat(), vh / bmp.height.toFloat())
            val drawW = bmp.width * scale
            val drawH = bmp.height * scale
            val offX = (vw - drawW) / 2f
            val offY = (vh - drawH) / 2f
            val nx = ((unscaledX - offX) / drawW).coerceIn(0f, 1f)
            val ny = ((unscaledY - offY) / drawH).coerceIn(0f, 1f)
            return Pair(nx, ny)
        }
        return Pair((unscaledX / vw).coerceIn(0f, 1f), (unscaledY / vh).coerceIn(0f, 1f))
    }

    fun tapKey(name: String) {
        VeyronixNative.sendKey(name, true)
        VeyronixNative.sendKey(name, false)
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black)
            .let { if (isFullscreen) it else it.statusBarsPadding().navigationBarsPadding() }
            .imePadding()
    ) {
        if (!isFullscreen) {
            Surface(
                color = VeyronixColors.BgCard,
                border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp)
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(peerName, color = VeyronixColors.TextPrimary, fontWeight = FontWeight.Bold, fontSize = 13.sp, maxLines = 1)
                        Text(
                            "$accessLevel · ${"%.0f".format(fps)} FPS · ${"%.1f".format(zoomScale)}x",
                            color = VeyronixColors.AccentBlueText,
                            fontSize = 10.sp,
                            maxLines = 1
                        )
                    }
                    OutlinedButton(
                        onClick = { setZoom(if (zoomScale > 1.05f) 1f else 2f) },
                        shape = RoundedCornerShape(7.dp),
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp)
                    ) {
                        Text(if (zoomScale > 1.05f) "1x" else "2x", color = VeyronixColors.TextPrimary, fontSize = 11.sp)
                    }
                    Button(
                        onClick = { isFullscreen = true },
                        colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.BgCardInner),
                        shape = RoundedCornerShape(7.dp),
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp)
                    ) {
                        Text("Tela cheia", color = Color.White, fontSize = 11.sp)
                    }
                    Button(
                        onClick = { showKeyboardBar = !showKeyboardBar },
                        colors = ButtonDefaults.buttonColors(
                            containerColor = if (showKeyboardBar) VeyronixColors.AccentBlue else VeyronixColors.BgCardInner
                        ),
                        shape = RoundedCornerShape(7.dp),
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp)
                    ) {
                        Text("Teclado", color = Color.White, fontSize = 11.sp)
                    }
                    Button(
                        onClick = {
                            setImmersiveFullscreen(activity, false)
                            onDisconnect()
                        },
                        colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.DangerRed),
                        shape = RoundedCornerShape(7.dp),
                        contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp)
                    ) {
                        Text("Sair", color = Color.White, fontSize = 11.sp)
                    }
                }
            }
        }

        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .clipToBounds()
                .onSizeChanged {
                    viewSize = it
                    panOffset = clampPan(panOffset, zoomScale)
                }
                .pointerInput(bitmap?.width, bitmap?.height) {
                    detectTapGestures(
                        onTap = { offset ->
                            val (nx, ny) = mapOffsetToNorm(offset.x, offset.y)
                            lastNormX = nx; lastNormY = ny
                            VeyronixNative.sendMouseMove(nx, ny)
                            VeyronixNative.sendMouseClick(0, true)
                            VeyronixNative.sendMouseClick(0, false)
                        },
                        onDoubleTap = { offset ->
                            val (nx, ny) = mapOffsetToNorm(offset.x, offset.y)
                            lastNormX = nx; lastNormY = ny
                            VeyronixNative.sendMouseMove(nx, ny)
                            repeat(2) {
                                VeyronixNative.sendMouseClick(0, true)
                                VeyronixNative.sendMouseClick(0, false)
                            }
                        },
                        onLongPress = { offset ->
                            val (nx, ny) = mapOffsetToNorm(offset.x, offset.y)
                            lastNormX = nx; lastNormY = ny
                            VeyronixNative.sendMouseMove(nx, ny)
                            VeyronixNative.sendMouseClick(1, true)
                            VeyronixNative.sendMouseClick(1, false)
                        }
                    )
                }
                .pointerInput(bitmap?.width, bitmap?.height) {
                    awaitEachGesture {
                        awaitFirstDown(requireUnconsumed = false)
                        var multiTouchSeen = false
                        do {
                            val event = awaitPointerEvent()
                            val active = event.changes.filter { it.pressed }
                            if (active.size >= 2) {
                                multiTouchSeen = true
                                // 2-finger pinch to zoom & pan across the zoomed screen
                                val zoomChange = event.calculateZoom()
                                val panChange = event.calculatePan()
                                if (zoomChange != 1f || panChange != Offset.Zero) {
                                    val newScale = (zoomScale * zoomChange).coerceIn(1f, 4f)
                                    zoomScale = newScale
                                    panOffset = clampPan(panOffset + panChange, newScale)
                                    active.forEach { it.consume() }
                                }
                            } else if (active.size == 1 && !multiTouchSeen) {
                                val ch = active.first()
                                val delta = ch.position - ch.previousPosition
                                if (delta.getDistance() > 2f) {
                                    val (nx, ny) = mapOffsetToNorm(ch.position.x, ch.position.y)
                                    lastNormX = nx; lastNormY = ny
                                    VeyronixNative.sendMouseMove(nx, ny)
                                    ch.consume()
                                }
                            }
                        } while (event.changes.any { it.pressed })
                    }
                },
            contentAlignment = Alignment.Center
        ) {
            if (bitmap != null) {
                Image(
                    bitmap = bitmap.asImageBitmap(),
                    contentDescription = "Tela Remota",
                    contentScale = ContentScale.Fit,
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer {
                            scaleX = zoomScale
                            scaleY = zoomScale
                            translationX = panOffset.x
                            translationY = panOffset.y
                        }
                )
            } else {
                Text(
                    "Conectado! Aguardando stream de vídeo criptografado...",
                    color = VeyronixColors.TextSecondary,
                    fontSize = 13.sp
                )
            }

            // Floating compact controls in fullscreen (or zoom controls when zoomed)
            if (isFullscreen) {
                Surface(
                    color = Color(0xAA0B0E14),
                    shape = RoundedCornerShape(20.dp),
                    border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .padding(10.dp)
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Text(
                            "-",
                            color = VeyronixColors.TextPrimary,
                            fontSize = 16.sp,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier
                                .clickable { setZoom(zoomScale - 0.5f) }
                                .padding(horizontal = 4.dp)
                        )
                        Text(
                            "${"%.1f".format(zoomScale)}x",
                            color = VeyronixColors.AccentBlueText,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.clickable { setZoom(1f) }
                        )
                        Text(
                            "+",
                            color = VeyronixColors.TextPrimary,
                            fontSize = 16.sp,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier
                                .clickable { setZoom(zoomScale + 0.5f) }
                                .padding(horizontal = 4.dp)
                        )
                        Text(
                            "Teclado",
                            color = if (showKeyboardBar) VeyronixColors.AccentBlueText else VeyronixColors.TextPrimary,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier
                                .clickable { showKeyboardBar = !showKeyboardBar }
                                .padding(horizontal = 4.dp)
                        )
                        Text(
                            "Restaurar",
                            color = VeyronixColors.TextPrimary,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier
                                .clickable { isFullscreen = false }
                                .padding(horizontal = 4.dp)
                        )
                    }
                }
            }
        }

        if (showKeyboardBar) {
            Surface(
                color = VeyronixColors.BgCard,
                border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(
                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        listOf(
                            "Esc" to { tapKey("Escape") },
                            "Tab" to { tapKey("Tab") },
                            "⌫" to { tapKey("Backspace") },
                            "▲" to { VeyronixNative.sendMouseScroll(0, 2) },
                            "▼" to { VeyronixNative.sendMouseScroll(0, -2) },
                            "Colar" to {
                                val cb = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                                val clipTxt = cb?.primaryClip?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
                                if (clipTxt.isNotEmpty()) {
                                    VeyronixNative.sendClipboardText(clipTxt)
                                }
                            },
                            "Dir." to {
                                VeyronixNative.sendMouseMove(lastNormX, lastNormY)
                                VeyronixNative.sendMouseClick(1, true)
                                VeyronixNative.sendMouseClick(1, false)
                            }
                        ).forEach { (label, action) ->
                            OutlinedButton(
                                onClick = action,
                                shape = RoundedCornerShape(6.dp),
                                contentPadding = PaddingValues(horizontal = 4.dp, vertical = 4.dp),
                                modifier = Modifier.weight(1f)
                            ) {
                                Text(label, color = VeyronixColors.TextPrimary, fontSize = 10.sp, maxLines = 1)
                            }
                        }
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        OutlinedTextField(
                            value = keyboardField,
                            onValueChange = { nextVal ->
                                val next = nextVal.text
                                when {
                                    next.isEmpty() -> {
                                        // User hit Backspace on sentinel -> send Backspace to PC!
                                        tapKey("Backspace")
                                    }
                                    next.startsWith(KB_SENTINEL) && next.length > KB_SENTINEL.length -> {
                                        val added = next.substring(KB_SENTINEL.length)
                                        VeyronixNative.sendText(added)
                                    }
                                    !next.startsWith(KB_SENTINEL) -> {
                                        VeyronixNative.sendText(next)
                                    }
                                }
                                keyboardField = TextFieldValue(KB_SENTINEL, TextRange(KB_SENTINEL.length))
                            },
                            placeholder = {
                                Text("Digite aqui para enviar ao PC...", color = VeyronixColors.TextMuted, fontSize = 12.sp)
                            },
                            singleLine = true,
                            colors = veyronixTextFieldColors(),
                            shape = RoundedCornerShape(8.dp),
                            modifier = Modifier
                                .weight(1f)
                                .focusRequester(kbFocusRequester)
                        )
                        Button(
                            onClick = {
                                tapKey("Enter")
                                keyboardField = TextFieldValue(KB_SENTINEL, TextRange(KB_SENTINEL.length))
                            },
                            colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue),
                            shape = RoundedCornerShape(8.dp)
                        ) {
                            Text("↵", color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MobileHomeScreen(
    nodeId: String,
    copiedBadge: Boolean,
    onCopyId: () -> Unit,
    remoteInput: String,
    onRemoteInputChange: (String) -> Unit,
    connectPassword: String,
    onConnectPasswordChange: (String) -> Unit,
    showPasswordField: Boolean,
    onTogglePasswordField: () -> Unit,
    revealPassword: Boolean,
    onToggleRevealPassword: () -> Unit,
    onConnect: (String) -> Unit,
    discoveredPeers: List<RecentDevice>,
    recents: List<RecentDevice>,
    sessionState: String,
    statusText: String,
    onSaveRecentToContact: (RecentDevice) -> Unit,
    onRemoveRecent: (RecentDevice) -> Unit,
    onOpenAllRecents: () -> Unit,
    onOpenSecurity: () -> Unit,
) {
    Box(modifier = Modifier.fillMaxSize()) {
        // Samurai watermark matching PC hero background
        Image(
            painter = painterResource(R.drawable.veyronix_logo_watermark),
            contentDescription = null,
            modifier = Modifier
                .size(240.dp)
                .align(Alignment.TopEnd)
                .offset(x = 24.dp, y = (-8).dp)
                .alpha(0.95f)
        )

        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            // Hero Headline
            Text(
                buildAnnotatedString {
                    withStyle(SpanStyle(color = VeyronixColors.TextPrimary, fontWeight = FontWeight.Bold)) {
                        append("Acesso remoto\nde forma ")
                    }
                    withStyle(SpanStyle(color = VeyronixColors.AccentBlueText, fontWeight = FontWeight.Bold)) {
                        append("simples.")
                    }
                },
                fontSize = 28.sp,
                lineHeight = 34.sp
            )
            Text(
                "Conecte-se a outros dispositivos ou permita que alguém acesse o seu, com segurança.",
                color = VeyronixColors.TextSecondary,
                fontSize = 13.sp
            )

            // Your ID Card
            Surface(
                color = VeyronixColors.BgCard,
                shape = RoundedCornerShape(12.dp),
                border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable(onClick = onCopyId)
            ) {
                Row(
                    modifier = Modifier.padding(14.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("SEU ID VEYRONIX", color = VeyronixColors.TextMuted, fontSize = 10.sp, fontWeight = FontWeight.Bold)
                        Spacer(Modifier.height(2.dp))
                        Text(nodeId, color = VeyronixColors.TextPrimary, fontSize = 22.sp, fontWeight = FontWeight.Bold)
                    }
                    Surface(
                        color = VeyronixColors.NavActiveBg,
                        shape = RoundedCornerShape(8.dp)
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp)
                        ) {
                            Icon(
                                painter = painterResource(R.drawable.ic_lets_copy),
                                contentDescription = "Copiar ID",
                                tint = if (copiedBadge) VeyronixColors.StatusOnline else VeyronixColors.AccentBlueText,
                                modifier = Modifier.size(16.dp)
                            )
                            Spacer(Modifier.width(5.dp))
                            Text(
                                if (copiedBadge) "Copiado!" else "Copiar",
                                color = if (copiedBadge) VeyronixColors.StatusOnline else VeyronixColors.AccentBlueText,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold
                            )
                        }
                    }
                }
            }

            // Primary Connect Card
            Surface(
                color = VeyronixColors.BgCard,
                shape = RoundedCornerShape(12.dp),
                border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(
                            modifier = Modifier
                                .size(42.dp)
                                .background(VeyronixColors.BgCardInner, RoundedCornerShape(10.dp)),
                            contentAlignment = Alignment.Center
                        ) {
                            Icon(
                                painter = painterResource(R.drawable.ic_lets_desktop_light),
                                contentDescription = null,
                                tint = VeyronixColors.TextPrimary,
                                modifier = Modifier.size(24.dp)
                            )
                        }
                        Spacer(Modifier.width(12.dp))
                        Column {
                            Text(
                                "Conectar a outro dispositivo",
                                color = VeyronixColors.TextPrimary,
                                fontSize = 15.sp,
                                fontWeight = FontWeight.Bold
                            )
                            Text(
                                "Digite o ID do dispositivo que deseja acessar:",
                                color = VeyronixColors.TextSecondary,
                                fontSize = 12.sp
                            )
                        }
                    }

                    OutlinedTextField(
                        value = remoteInput,
                        onValueChange = onRemoteInputChange,
                        placeholder = { Text("Digite o ID ou IP:porta...", color = VeyronixColors.TextMuted) },
                        singleLine = true,
                        colors = veyronixTextFieldColors(),
                        shape = RoundedCornerShape(8.dp),
                        modifier = Modifier.fillMaxWidth()
                    )

                    Text(
                        if (showPasswordField) "Ocultar senha" else "+ Usar senha de acesso",
                        color = VeyronixColors.TextMuted,
                        fontSize = 11.5.sp,
                        modifier = Modifier.clickable(onClick = onTogglePasswordField)
                    )

                    if (showPasswordField) {
                        OutlinedTextField(
                            value = connectPassword,
                            onValueChange = onConnectPasswordChange,
                            placeholder = { Text("Senha do host remoto", color = VeyronixColors.TextMuted) },
                            singleLine = true,
                            visualTransformation = if (revealPassword) VisualTransformation.None else PasswordVisualTransformation(),
                            trailingIcon = {
                                IconButton(onClick = onToggleRevealPassword) {
                                    Icon(
                                        painter = painterResource(
                                            if (revealPassword) R.drawable.ic_lets_eye_off else R.drawable.ic_lets_eye
                                        ),
                                        contentDescription = "Mostrar senha",
                                        tint = VeyronixColors.TextSecondary,
                                        modifier = Modifier.size(18.dp)
                                    )
                                }
                            },
                            colors = veyronixTextFieldColors(),
                            shape = RoundedCornerShape(8.dp),
                            modifier = Modifier.fillMaxWidth()
                        )
                    }

                    Button(
                        onClick = { onConnect(remoteInput.trim()) },
                        colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue),
                        shape = RoundedCornerShape(8.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(44.dp)
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_lets_arrow_right),
                            contentDescription = null,
                            tint = Color.White,
                            modifier = Modifier.size(18.dp)
                        )
                        Spacer(Modifier.width(8.dp))
                        Text("Conectar", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                    }

                    if (sessionState == "error" && statusText.isNotBlank()) {
                        Surface(
                            color = Color(0x33C82A34),
                            shape = RoundedCornerShape(8.dp),
                            border = BorderStroke(1.dp, VeyronixColors.DangerRed),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text(
                                statusText,
                                color = VeyronixColors.TextPrimary,
                                fontSize = 11.5.sp,
                                modifier = Modifier.padding(10.dp)
                            )
                        }
                    }
                }
            }

            // Recents Preview Card
            Surface(
                color = VeyronixColors.BgCard,
                shape = RoundedCornerShape(12.dp),
                border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_lets_time_light),
                            contentDescription = null,
                            tint = VeyronixColors.TextSecondary,
                            modifier = Modifier.size(18.dp)
                        )
                        Spacer(Modifier.width(6.dp))
                        Text(
                            "Conexões Recentes",
                            color = VeyronixColors.TextPrimary,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier.weight(1f)
                        )
                        Text(
                            "Ver todas →",
                            color = VeyronixColors.AccentBlueText,
                            fontSize = 12.sp,
                            modifier = Modifier.clickable(onClick = onOpenAllRecents)
                        )
                    }
                    val homeList = if (discoveredPeers.isNotEmpty()) discoveredPeers else recents
                    if (homeList.isEmpty()) {
                        Text(
                            "Nenhuma conexão recente ainda. Digite o IP:7070 ou ID do PC acima.",
                            color = VeyronixColors.TextMuted,
                            fontSize = 12.sp
                        )
                    } else {
                        homeList.take(3).forEach { r ->
                            var menuExpanded by remember(r.target) { mutableStateOf(false) }
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { onConnect(r.target) }
                                    .padding(vertical = 4.dp)
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(34.dp)
                                        .background(VeyronixColors.BgCardInner, RoundedCornerShape(8.dp)),
                                    contentAlignment = Alignment.Center
                                ) {
                                    Icon(
                                        painter = painterResource(
                                            if (r.platform.contains("android")) R.drawable.ic_lets_mobile
                                            else R.drawable.ic_lets_desktop_light
                                        ),
                                        contentDescription = null,
                                        tint = VeyronixColors.TextSecondary,
                                        modifier = Modifier.size(18.dp)
                                    )
                                }
                                Spacer(Modifier.width(10.dp))
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(r.name, color = VeyronixColors.TextPrimary, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        Box(
                                            modifier = Modifier
                                                .size(6.dp)
                                                .background(
                                                    if (r.online) VeyronixColors.StatusOnline else VeyronixColors.StatusOffline,
                                                    CircleShape
                                                )
                                        )
                                        Spacer(Modifier.width(5.dp))
                                        Text(
                                            if (r.online) "Online · ${r.target}" else r.target,
                                            color = if (r.online) VeyronixColors.StatusOnline else VeyronixColors.TextSecondary,
                                            fontSize = 11.sp
                                        )
                                    }
                                }
                                Box {
                                    IconButton(
                                        onClick = { menuExpanded = true },
                                        modifier = Modifier.size(28.dp)
                                    ) {
                                        Icon(
                                            painter = painterResource(R.drawable.ic_lets_more),
                                            contentDescription = "Opções",
                                            tint = VeyronixColors.TextMuted,
                                            modifier = Modifier.size(18.dp)
                                        )
                                    }
                                    DropdownMenu(
                                        expanded = menuExpanded,
                                        onDismissRequest = { menuExpanded = false },
                                        containerColor = VeyronixColors.BgCardInner
                                    ) {
                                        DropdownMenuItem(
                                            text = { Text("Conectar", color = VeyronixColors.TextPrimary) },
                                            onClick = {
                                                menuExpanded = false
                                                onConnect(r.target)
                                            }
                                        )
                                        DropdownMenuItem(
                                            text = { Text("Salvar nos Contatos", color = VeyronixColors.TextPrimary) },
                                            onClick = {
                                                menuExpanded = false
                                                onSaveRecentToContact(r)
                                            }
                                        )
                                        if (!r.online) {
                                            DropdownMenuItem(
                                                text = { Text("Remover", color = VeyronixColors.DangerRed) },
                                                onClick = {
                                                    menuExpanded = false
                                                    onRemoveRecent(r)
                                                }
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Security Card
            Surface(
                color = VeyronixColors.BgCard,
                shape = RoundedCornerShape(12.dp),
                border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    modifier = Modifier.padding(16.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(
                                painter = painterResource(R.drawable.ic_lets_shield_fill),
                                contentDescription = null,
                                tint = VeyronixColors.AccentBlueText,
                                modifier = Modifier.size(18.dp)
                            )
                            Spacer(Modifier.width(6.dp))
                            Text(
                                "Segurança em primeiro lugar",
                                color = VeyronixColors.TextPrimary,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.Bold
                            )
                        }
                        Text(
                            "Suas conexões são protegidas com criptografia de ponta a ponta.",
                            color = VeyronixColors.TextSecondary,
                            fontSize = 12.sp
                        )
                        Text(
                            "Saiba mais →",
                            color = VeyronixColors.AccentBlueText,
                            fontSize = 12.sp,
                            modifier = Modifier.clickable(onClick = onOpenSecurity)
                        )
                    }
                    Image(
                        painter = painterResource(R.drawable.veyronix_security_shield),
                        contentDescription = "Segurança",
                        modifier = Modifier.size(72.dp)
                    )
                }
            }

            Text(statusText, color = VeyronixColors.TextMuted, fontSize = 11.sp)
        }
    }
}

@Composable
private fun MobileRecentsScreen(
    discoveredPeers: List<RecentDevice>,
    recents: List<RecentDevice>,
    onConnect: (RecentDevice) -> Unit,
    onSaveContact: (RecentDevice) -> Unit,
    onRemove: (RecentDevice) -> Unit,
) {
    LazyColumn(
        contentPadding = PaddingValues(18.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        if (discoveredPeers.isNotEmpty()) {
            item {
                Text("DESCOBERTOS NA LAN (ONLINE)", color = VeyronixColors.StatusOnline, fontSize = 11.sp, fontWeight = FontWeight.Bold)
            }
            items(discoveredPeers) { p ->
                Surface(
                    color = VeyronixColors.BgCard,
                    shape = RoundedCornerShape(12.dp),
                    border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Row(
                        modifier = Modifier.padding(14.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(p.name, color = VeyronixColors.TextPrimary, fontWeight = FontWeight.Bold, fontSize = 14.sp)
                            Text("${p.target} · ID ${formatVeyronixId(p.veyronixId)}", color = VeyronixColors.StatusOnline, fontSize = 11.sp)
                        }
                        OutlinedButton(
                            onClick = { onSaveContact(p) },
                            shape = RoundedCornerShape(8.dp),
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 6.dp)
                        ) {
                            Text("+ Contato", color = VeyronixColors.TextPrimary, fontSize = 11.sp)
                        }
                        Spacer(Modifier.width(6.dp))
                        Button(
                            onClick = { onConnect(p) },
                            colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue),
                            shape = RoundedCornerShape(8.dp),
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp)
                        ) {
                            Text("Conectar", color = Color.White, fontSize = 12.sp)
                        }
                    }
                }
            }
        }
        item {
            Text("Conexões Recentes", color = VeyronixColors.TextPrimary, fontSize = 22.sp, fontWeight = FontWeight.Bold)
            Text("Histórico real de dispositivos conectados", color = VeyronixColors.TextSecondary, fontSize = 12.sp)
            Spacer(Modifier.height(6.dp))
        }
        if (recents.isEmpty()) {
            item {
                Text("Nenhuma conexão registrada ainda.", color = VeyronixColors.TextMuted, fontSize = 13.sp)
            }
        }
        items(recents) { r ->
            Surface(
                color = VeyronixColors.BgCard,
                shape = RoundedCornerShape(12.dp),
                border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(
                            painter = painterResource(R.drawable.ic_lets_desktop_light),
                            contentDescription = null,
                            tint = if (r.online) VeyronixColors.StatusOnline else VeyronixColors.TextSecondary,
                            modifier = Modifier.size(22.dp)
                        )
                        Spacer(Modifier.width(10.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(r.name, color = VeyronixColors.TextPrimary, fontWeight = FontWeight.Bold, fontSize = 14.sp)
                            Text("${r.target} · ID ${formatVeyronixId(r.veyronixId)}", color = VeyronixColors.TextSecondary, fontSize = 11.sp)
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button(
                            onClick = { onConnect(r) },
                            colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue),
                            shape = RoundedCornerShape(8.dp)
                        ) {
                            Text("Conectar", color = Color.White, fontSize = 12.sp)
                        }
                        OutlinedButton(onClick = { onSaveContact(r) }, shape = RoundedCornerShape(8.dp)) {
                            Text("+ Contato", color = VeyronixColors.TextPrimary, fontSize = 12.sp)
                        }
                        TextButton(onClick = { onRemove(r) }) {
                            Text("Remover", color = VeyronixColors.DangerRed, fontSize = 12.sp)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MobileContactsScreen(
    contacts: List<ContactItem>,
    onAdd: (String, String, String, Boolean) -> Unit,
    onToggleAutoAccept: (ContactItem) -> Unit,
    onConnect: (ContactItem) -> Unit,
    onDelete: (ContactItem) -> Unit,
) {
    var name by remember { mutableStateOf("") }
    var target by remember { mutableStateOf("") }
    var tag by remember { mutableStateOf("") }
    var autoAccept by remember { mutableStateOf(false) }
    var showForm by remember { mutableStateOf(false) }

    LazyColumn(
        contentPadding = PaddingValues(18.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("Contatos", color = VeyronixColors.TextPrimary, fontSize = 22.sp, fontWeight = FontWeight.Bold)
                    Text("Dispositivos confiáveis salvos", color = VeyronixColors.TextSecondary, fontSize = 12.sp)
                }
                Button(
                    onClick = { showForm = !showForm },
                    colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue),
                    shape = RoundedCornerShape(8.dp)
                ) {
                    Text(if (showForm) "Fechar" else "+ Novo", color = Color.White, fontSize = 12.sp)
                }
            }
        }
        if (showForm) {
            item {
                Surface(
                    color = VeyronixColors.BgCard,
                    shape = RoundedCornerShape(12.dp),
                    border = BorderStroke(1.dp, VeyronixColors.AccentBlue),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(value = name, onValueChange = { name = it }, label = { Text("Nome") }, singleLine = true, colors = veyronixTextFieldColors(), modifier = Modifier.fillMaxWidth())
                        OutlinedTextField(value = target, onValueChange = { target = it }, label = { Text("ID ou IP:porta") }, singleLine = true, colors = veyronixTextFieldColors(), modifier = Modifier.fillMaxWidth())
                        OutlinedTextField(value = tag, onValueChange = { tag = it }, label = { Text("Tag (opcional)") }, singleLine = true, colors = veyronixTextFieldColors(), modifier = Modifier.fillMaxWidth())
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Checkbox(checked = autoAccept, onCheckedChange = { autoAccept = it })
                            Text("Conectar sem pedir permissão (Normal, sem Adm)", color = VeyronixColors.TextPrimary, fontSize = 12.sp)
                        }
                        Button(
                            onClick = {
                                if (name.isNotBlank() && target.isNotBlank()) {
                                    onAdd(name.trim(), target.trim(), tag.trim(), autoAccept)
                                    name = ""; target = ""; tag = ""; autoAccept = false; showForm = false
                                }
                            },
                            colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text("Salvar Contato", color = Color.White)
                        }
                    }
                }
            }
        }
        items(contacts, key = { it.id }) { c ->
            Surface(
                color = VeyronixColors.BgCard,
                shape = RoundedCornerShape(12.dp),
                border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    modifier = Modifier.padding(14.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_lets_desktop_light),
                        contentDescription = null,
                        tint = VeyronixColors.AccentBlueText,
                        modifier = Modifier.size(22.dp)
                    )
                    Spacer(Modifier.width(10.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(c.name, color = VeyronixColors.TextPrimary, fontWeight = FontWeight.Bold, fontSize = 14.sp)
                        Text("${c.target} ${if (c.tag.isNotBlank()) "· [${c.tag}]" else ""}", color = VeyronixColors.TextSecondary, fontSize = 11.sp)
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.clickable { onToggleAutoAccept(c) }
                        ) {
                            Checkbox(checked = c.trustedAutoAccept, onCheckedChange = { onToggleAutoAccept(c) })
                            Text(
                                if (c.trustedAutoAccept) "Auto-acesso ativo (sem Adm)" else "Auto-acesso (sem Adm)",
                                color = if (c.trustedAutoAccept) VeyronixColors.StatusOnline else VeyronixColors.TextMuted,
                                fontSize = 11.sp
                            )
                        }
                    }
                    Button(
                        onClick = { onConnect(c) },
                        colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue),
                        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
                        shape = RoundedCornerShape(8.dp)
                    ) {
                        Text("Conectar", color = Color.White, fontSize = 11.sp)
                    }
                    IconButton(onClick = { onDelete(c) }) {
                        Icon(
                            painter = painterResource(R.drawable.ic_lets_close),
                            contentDescription = "Excluir",
                            tint = VeyronixColors.DangerRed,
                            modifier = Modifier.size(18.dp)
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun MobileSettingsScreen(
    nodeId: String,
    deviceName: String,
    onDeviceNameChange: (String) -> Unit,
    listenPort: String,
    onListenPortChange: (String) -> Unit,
    relayAddr: String,
    onRelayAddrChange: (String) -> Unit,
    perms: SessionPermissionsUi,
    onPermsChange: (SessionPermissionsUi) -> Unit,
    onSaved: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        Text("Configurações", color = VeyronixColors.TextPrimary, fontSize = 22.sp, fontWeight = FontWeight.Bold)

        Surface(
            color = VeyronixColors.BgCard,
            shape = RoundedCornerShape(12.dp),
            border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Identidade e Rede", color = VeyronixColors.TextPrimary, fontWeight = FontWeight.Bold, fontSize = 14.sp)
                Text("ID Veyronix: $nodeId", color = VeyronixColors.AccentBlueText, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                OutlinedTextField(value = deviceName, onValueChange = onDeviceNameChange, label = { Text("Nome do dispositivo") }, singleLine = true, colors = veyronixTextFieldColors(), modifier = Modifier.fillMaxWidth())
                OutlinedTextField(value = listenPort, onValueChange = onListenPortChange, label = { Text("Porta TCP padrão") }, singleLine = true, colors = veyronixTextFieldColors(), modifier = Modifier.fillMaxWidth())
                OutlinedTextField(value = relayAddr, onValueChange = onRelayAddrChange, label = { Text("Servidor Relay (opcional)") }, singleLine = true, colors = veyronixTextFieldColors(), modifier = Modifier.fillMaxWidth())
            }
        }

        Surface(
            color = VeyronixColors.BgCard,
            shape = RoundedCornerShape(12.dp),
            border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(modifier = Modifier.padding(14.dp)) {
                Text("Permissões Padrão", color = VeyronixColors.TextPrimary, fontWeight = FontWeight.Bold, fontSize = 14.sp)
                Spacer(Modifier.height(6.dp))
                PermissionToggleRow(R.drawable.ic_lets_desktop_light, "Controlar toque e tela", perms.allowControl) { onPermsChange(perms.copy(allowControl = it)) }
                PermissionToggleRow(R.drawable.ic_lets_sound, "Permitir ouvir som", perms.allowAudio) { onPermsChange(perms.copy(allowAudio = it)) }
                PermissionToggleRow(R.drawable.ic_lets_copy, "Permitir copiar e colar", perms.allowClipboard) { onPermsChange(perms.copy(allowClipboard = it)) }
                PermissionToggleRow(R.drawable.ic_lets_widget, "Abrir/fechar apps e janelas", perms.allowWindowMgmt) { onPermsChange(perms.copy(allowWindowMgmt = it)) }
                PermissionToggleRow(R.drawable.ic_lets_folder, "Transferência de arquivos", perms.allowFileTransfer) { onPermsChange(perms.copy(allowFileTransfer = it)) }
            }
        }

        Button(
            onClick = onSaved,
            colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue),
            shape = RoundedCornerShape(8.dp),
            modifier = Modifier.fillMaxWidth()
        ) {
            Text("Salvar Configurações", color = Color.White, fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
private fun MobileAboutScreen(
    appVersion: String,
    isCheckingUpdate: Boolean,
    downloadProgress: Int?,
    updateStatusMsg: String?,
    availableRelease: AndroidReleaseInfo?,
    onCheckUpdates: () -> Unit,
    onInstallUpdate: (AndroidReleaseInfo) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Image(
                painter = painterResource(R.drawable.veyronix_logo_light),
                contentDescription = "Veyronix Logo",
                modifier = Modifier.size(64.dp)
            )
            Spacer(Modifier.width(14.dp))
            Column {
                Text("Veyronix", color = VeyronixColors.TextPrimary, fontSize = 26.sp, fontWeight = FontWeight.Bold)
                Text("Conecte. Controle. Faça mais.", color = VeyronixColors.AccentBlueText, fontSize = 13.sp)
                Text("v$appVersion · MIT + No Capture License (MITNC-1.1)", color = VeyronixColors.TextMuted, fontSize = 11.sp)
            }
        }
        Surface(
            color = VeyronixColors.BgCard,
            shape = RoundedCornerShape(12.dp),
            border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("Arquitetura e Créditos", color = VeyronixColors.TextPrimary, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                Text("• Autoria: Assinado por resenhadev", color = VeyronixColors.TextSecondary, fontSize = 12.5.sp)
                Text("• Núcleo compartilhado em Rust (JNI / NDK)", color = VeyronixColors.TextSecondary, fontSize = 12.5.sp)
                Text("• Criptografia E2E: Ed25519 + X25519 + ChaCha20-Poly1305", color = VeyronixColors.TextSecondary, fontSize = 12.5.sp)
                Text("• Compressão de vídeo: XOR-delta + LZ4", color = VeyronixColors.TextSecondary, fontSize = 12.5.sp)
                Text("• Ícones: Lets Icons (Free Icon Pack 1800+) por Leonid Tsvetkov · CC BY 4.0", color = VeyronixColors.TextSecondary, fontSize = 12.5.sp)
            }
        }
        Surface(
            color = VeyronixColors.BgCard,
            shape = RoundedCornerShape(12.dp),
            border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Atualizações (GitHub)", color = VeyronixColors.TextPrimary, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                if (updateStatusMsg != null) {
                    Text(updateStatusMsg, color = VeyronixColors.AccentBlueText, fontSize = 12.sp)
                }
                if (downloadProgress != null) {
                    LinearProgressIndicator(
                        progress = { downloadProgress / 100f },
                        color = VeyronixColors.AccentBlue,
                        modifier = Modifier.fillMaxWidth()
                    )
                }
                if (availableRelease != null) {
                    Button(
                        enabled = downloadProgress == null,
                        onClick = { onInstallUpdate(availableRelease) },
                        colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue),
                        shape = RoundedCornerShape(8.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("Baixar e instalar ${availableRelease.tag}", color = Color.White)
                    }
                } else {
                    OutlinedButton(
                        enabled = !isCheckingUpdate && downloadProgress == null,
                        onClick = onCheckUpdates,
                        shape = RoundedCornerShape(8.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text(
                            if (isCheckingUpdate) "Verificando..." else "Verificar atualizações",
                            color = VeyronixColors.TextPrimary
                        )
                    }
                }
            }
        }
    }
}
