package com.veyronix.app

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val nodeId = runCatching { VeyronixNative.generateNodeId() }.getOrDefault("960 527 471")
        setContent {
            VeyronixMobileApp(nodeId = nodeId)
        }
    }
}

@Composable
fun VeyronixMobileApp(nodeId: String) {
    val context = LocalContext.current
    var activeTab by remember { mutableStateOf(MobileTab.Inicio) }
    var remoteInput by remember { mutableStateOf("") }
    var statusText by remember { mutableStateOf("Pronto para conectar · E2E ChaCha20-Poly1305") }
    var showSecurityDialog by remember { mutableStateOf(false) }
    var pendingRequest by remember { mutableStateOf<IncomingRequestUi?>(null) }

    var defaultPerms by remember { mutableStateOf(SessionPermissionsUi()) }
    var deviceName by remember { mutableStateOf(android.os.Build.MODEL ?: "ANDROID-VEYRONIX") }
    var listenPort by remember { mutableStateOf("7070") }
    var relayAddr by remember { mutableStateOf("") }
    var copiedBadge by remember { mutableStateOf(false) }

    val recents = remember {
        mutableStateListOf(
            RecentDevice("DESKTOP-7F3KQ2A", "192.168.1.15:7070", "418 902 331", "windows", true),
            RecentDevice("LAPTOP-4B6D9P1", "192.168.1.24:7070", "772 190 845", "linux-x11", false),
            RecentDevice("PC-GAMER", "192.168.1.40:7070", "851 344 912", "windows", true),
        )
    }

    val contacts = remember {
        mutableStateListOf(
            ContactItem(1, "PC-GAMER", "192.168.1.40:7070", "Casa", "Desktop principal", true),
            ContactItem(2, "SERVIDOR-LINUX", "192.168.1.10:7070", "Trabalho", "Ubuntu 24.04", true),
        )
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
                    onConnect = { target ->
                        if (target.isNotBlank()) {
                            statusText = "Solicitação enviada para $target..."
                            recents.removeAll { it.target == target }
                            recents.add(0, RecentDevice(target, target, target, "desktop", true))
                        }
                    },
                    recents = recents,
                    statusText = statusText,
                    onOpenAllRecents = { activeTab = MobileTab.Recentes },
                    onOpenSecurity = { showSecurityDialog = true },
                    onSimulateIncoming = {
                        pendingRequest = IncomingRequestUi(
                            deviceName = "PC-ESCRITORIO",
                            remoteIp = "192.168.1.42",
                            veyronixId = "418 902 331",
                            platform = "windows",
                            permissions = defaultPerms
                        )
                    }
                )
                MobileTab.Recentes -> MobileRecentsScreen(
                    recents = recents,
                    onConnect = { statusText = "Conectando a ${it.name} (${it.target})..." },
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
                        statusText = "${r.name} salvo nos Contatos."
                    },
                    onRemove = { recents.remove(it) }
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
                    },
                    onToggleAutoAccept = { c ->
                        val idx = contacts.indexOfFirst { it.id == c.id }
                        if (idx >= 0) {
                            contacts[idx] = c.copy(trustedAutoAccept = !c.trustedAutoAccept)
                        }
                    },
                    onConnect = { statusText = "Conectando a ${it.name} (${it.target})..." },
                    onDelete = { contacts.remove(it) }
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
                    onPermsChange = { defaultPerms = it },
                    onSaved = { statusText = "Configurações salvas." }
                )
                MobileTab.Sobre -> MobileAboutScreen()
            }
            }
        }
    }

    pendingRequest?.let { req ->
        IncomingRequestDialog(
            request = req,
            onDecision = { decision, granted ->
                pendingRequest = null
                statusText = when (decision) {
                    AccessDecision.ADMIN -> "Acesso de Adm concedido para ${req.deviceName} (som=${granted.allowAudio}, clip=${granted.allowClipboard})"
                    AccessDecision.NORMAL -> "Acesso Normal concedido para ${req.deviceName}"
                    AccessDecision.DENY -> "Acesso negado para ${req.deviceName}"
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

@Composable
private fun MobileHomeScreen(
    nodeId: String,
    copiedBadge: Boolean,
    onCopyId: () -> Unit,
    remoteInput: String,
    onRemoteInputChange: (String) -> Unit,
    onConnect: (String) -> Unit,
    recents: List<RecentDevice>,
    statusText: String,
    onOpenAllRecents: () -> Unit,
    onOpenSecurity: () -> Unit,
    onSimulateIncoming: () -> Unit,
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
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedBorderColor = VeyronixColors.AccentBlue,
                            unfocusedBorderColor = VeyronixColors.BorderInput,
                            focusedContainerColor = VeyronixColors.BgInput,
                            unfocusedContainerColor = VeyronixColors.BgInput,
                            focusedTextColor = VeyronixColors.TextPrimary,
                            unfocusedTextColor = VeyronixColors.TextPrimary
                        ),
                        shape = RoundedCornerShape(8.dp),
                        modifier = Modifier.fillMaxWidth()
                    )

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
                    recents.take(3).forEach { r ->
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
                                        if (r.online) "Online" else "Offline",
                                        color = if (r.online) VeyronixColors.StatusOnline else VeyronixColors.StatusOffline,
                                        fontSize = 11.sp
                                    )
                                }
                            }
                            Icon(
                                painter = painterResource(R.drawable.ic_lets_more),
                                contentDescription = "Opções",
                                tint = VeyronixColors.TextMuted,
                                modifier = Modifier.size(18.dp)
                            )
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
                        Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            Text(
                                "Saiba mais →",
                                color = VeyronixColors.AccentBlueText,
                                fontSize = 12.sp,
                                modifier = Modifier.clickable(onClick = onOpenSecurity)
                            )
                            Text(
                                "Testar pop-up",
                                color = VeyronixColors.TextMuted,
                                fontSize = 12.sp,
                                modifier = Modifier.clickable(onClick = onSimulateIncoming)
                            )
                        }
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
    recents: List<RecentDevice>,
    onConnect: (RecentDevice) -> Unit,
    onSaveContact: (RecentDevice) -> Unit,
    onRemove: (RecentDevice) -> Unit,
) {
    LazyColumn(
        contentPadding = PaddingValues(18.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        item {
            Text("Conexões Recentes", color = VeyronixColors.TextPrimary, fontSize = 22.sp, fontWeight = FontWeight.Bold)
            Text("Histórico de dispositivos conectados", color = VeyronixColors.TextSecondary, fontSize = 12.sp)
            Spacer(Modifier.height(6.dp))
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
                            Text("${r.target} · ID ${r.veyronixId}", color = VeyronixColors.TextSecondary, fontSize = 11.sp)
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
                        OutlinedTextField(value = name, onValueChange = { name = it }, label = { Text("Nome") }, modifier = Modifier.fillMaxWidth())
                        OutlinedTextField(value = target, onValueChange = { target = it }, label = { Text("ID ou IP:porta") }, modifier = Modifier.fillMaxWidth())
                        OutlinedTextField(value = tag, onValueChange = { tag = it }, label = { Text("Tag (opcional)") }, modifier = Modifier.fillMaxWidth())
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
                OutlinedTextField(value = deviceName, onValueChange = onDeviceNameChange, label = { Text("Nome do dispositivo") }, modifier = Modifier.fillMaxWidth())
                OutlinedTextField(value = listenPort, onValueChange = onListenPortChange, label = { Text("Porta TCP") }, modifier = Modifier.fillMaxWidth())
                OutlinedTextField(value = relayAddr, onValueChange = onRelayAddrChange, label = { Text("Servidor Relay (opcional)") }, modifier = Modifier.fillMaxWidth())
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
private fun MobileAboutScreen() {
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
                Text("v0.1.0 · MIT + No Capture License (MITNC-1.1)", color = VeyronixColors.TextMuted, fontSize = 11.sp)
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
                Text("• Núcleo compartilhado em Rust (JNI / NDK)", color = VeyronixColors.TextSecondary, fontSize = 12.5.sp)
                Text("• Criptografia E2E: Ed25519 + X25519 + ChaCha20-Poly1305", color = VeyronixColors.TextSecondary, fontSize = 12.5.sp)
                Text("• Compressão de vídeo: XOR-delta + LZ4", color = VeyronixColors.TextSecondary, fontSize = 12.5.sp)
                Text("• Ícones: Lets Icons (Free Icon Pack 1800+) por Leonid Tsvetkov · CC BY 4.0", color = VeyronixColors.TextSecondary, fontSize = 12.5.sp)
            }
        }
    }
}
