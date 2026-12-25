package com.veyronix.app

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog

@Composable
fun IncomingRequestDialog(
    request: IncomingRequestUi,
    onDecision: (AccessDecision, SessionPermissionsUi) -> Unit,
) {
    var perms by remember(request) { mutableStateOf(request.permissions) }

    Dialog(onDismissRequest = { onDecision(AccessDecision.DENY, perms) }) {
        Surface(
            color = VeyronixColors.BgCard,
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.5.dp, VeyronixColors.AccentBlue),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(
                modifier = Modifier.padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                // Header
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Image(
                        painter = painterResource(R.drawable.veyronix_logo_light),
                        contentDescription = "Veyronix",
                        modifier = Modifier.size(34.dp)
                    )
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            "Solicitação de Acesso",
                            color = VeyronixColors.TextPrimary,
                            fontSize = 15.sp,
                            fontWeight = FontWeight.Bold
                        )
                        Text(
                            "Um dispositivo deseja controlar este aparelho",
                            color = VeyronixColors.TextSecondary,
                            fontSize = 11.sp
                        )
                    }
                    Surface(
                        color = VeyronixColors.NavActiveBg,
                        shape = RoundedCornerShape(6.dp)
                    ) {
                        Text(
                            request.platform,
                            color = VeyronixColors.AccentBlueText,
                            fontSize = 10.sp,
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp)
                        )
                    }
                }

                // Caller info: Nome, ID e IP
                Surface(
                    color = VeyronixColors.BgCardInner,
                    shape = RoundedCornerShape(10.dp),
                    border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Row(
                        modifier = Modifier.padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        Box(
                            modifier = Modifier
                                .size(40.dp)
                                .background(VeyronixColors.BgInput, RoundedCornerShape(8.dp)),
                            contentAlignment = Alignment.Center
                        ) {
                            Icon(
                                painter = painterResource(
                                    if (request.platform.contains("android", ignoreCase = true))
                                        R.drawable.ic_lets_mobile
                                    else
                                        R.drawable.ic_lets_desktop_light
                                ),
                                contentDescription = null,
                                tint = VeyronixColors.AccentBlueText,
                                modifier = Modifier.size(22.dp)
                            )
                        }
                        Column {
                            Text(
                                request.deviceName,
                                color = VeyronixColors.TextPrimary,
                                fontSize = 15.sp,
                                fontWeight = FontWeight.Bold
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                Text("ID:", color = VeyronixColors.TextMuted, fontSize = 11.sp)
                                Text(
                                    request.veyronixId,
                                    color = VeyronixColors.AccentBlueText,
                                    fontSize = 11.5.sp,
                                    fontWeight = FontWeight.SemiBold
                                )
                                Text("·", color = VeyronixColors.TextMuted, fontSize = 11.sp)
                                Text("IP:", color = VeyronixColors.TextMuted, fontSize = 11.sp)
                                Text(
                                    request.remoteIp,
                                    color = VeyronixColors.TextPrimary,
                                    fontSize = 11.5.sp
                                )
                            }
                        }
                    }
                }

                Text(
                    "PERMISSÕES DESTA SESSÃO",
                    color = VeyronixColors.TextMuted,
                    fontSize = 10.sp,
                    fontWeight = FontWeight.Bold
                )

                Surface(
                    color = VeyronixColors.BgInput,
                    shape = RoundedCornerShape(10.dp),
                    border = BorderStroke(1.dp, VeyronixColors.BorderSubtle),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                        verticalArrangement = Arrangement.spacedBy(2.dp)
                    ) {
                        PermissionToggleRow(
                            iconRes = R.drawable.ic_lets_desktop_light,
                            label = "Controlar toque e tela",
                            checked = perms.allowControl,
                            onCheckedChange = { perms = perms.copy(allowControl = it) }
                        )
                        PermissionToggleRow(
                            iconRes = R.drawable.ic_lets_sound,
                            label = "Permitir ouvir som",
                            checked = perms.allowAudio,
                            onCheckedChange = { perms = perms.copy(allowAudio = it) }
                        )
                        PermissionToggleRow(
                            iconRes = R.drawable.ic_lets_copy,
                            label = "Permitir copiar e colar",
                            checked = perms.allowClipboard,
                            onCheckedChange = { perms = perms.copy(allowClipboard = it) }
                        )
                        PermissionToggleRow(
                            iconRes = R.drawable.ic_lets_widget,
                            label = "Abrir/fechar apps e janelas",
                            checked = perms.allowWindowMgmt,
                            onCheckedChange = { perms = perms.copy(allowWindowMgmt = it) }
                        )
                        PermissionToggleRow(
                            iconRes = R.drawable.ic_lets_folder,
                            label = "Transferência de arquivos",
                            checked = perms.allowFileTransfer,
                            onCheckedChange = { perms = perms.copy(allowFileTransfer = it) }
                        )
                    }
                }

                // 3 Action Buttons: Acesso de Adm | Acesso Normal | Negar Acesso
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Button(
                            onClick = { onDecision(AccessDecision.ADMIN, perms) },
                            colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentIndigo),
                            shape = RoundedCornerShape(8.dp),
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 10.dp),
                            modifier = Modifier.weight(1f)
                        ) {
                            Icon(
                                painter = painterResource(R.drawable.ic_lets_key),
                                contentDescription = null,
                                tint = Color.White,
                                modifier = Modifier.size(16.dp)
                            )
                            Spacer(Modifier.width(5.dp))
                            Text("Acesso de Adm", color = Color.White, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                        }
                        Button(
                            onClick = { onDecision(AccessDecision.NORMAL, perms) },
                            colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.AccentBlue),
                            shape = RoundedCornerShape(8.dp),
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 10.dp),
                            modifier = Modifier.weight(1f)
                        ) {
                            Icon(
                                painter = painterResource(R.drawable.ic_lets_check),
                                contentDescription = null,
                                tint = Color.White,
                                modifier = Modifier.size(16.dp)
                            )
                            Spacer(Modifier.width(5.dp))
                            Text("Acesso Normal", color = Color.White, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                        }
                    }
                    Button(
                        onClick = { onDecision(AccessDecision.DENY, perms) },
                        colors = ButtonDefaults.buttonColors(containerColor = VeyronixColors.DangerRed),
                        shape = RoundedCornerShape(8.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_lets_close),
                            contentDescription = null,
                            tint = Color.White,
                            modifier = Modifier.size(16.dp)
                        )
                        Spacer(Modifier.width(6.dp))
                        Text("Negar Acesso", color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                    }
                }
            }
        }
    }
}

@Composable
fun PermissionToggleRow(
    iconRes: Int,
    label: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 2.dp)
    ) {
        Icon(
            painter = painterResource(iconRes),
            contentDescription = null,
            tint = if (checked) VeyronixColors.AccentBlueText else VeyronixColors.TextMuted,
            modifier = Modifier.size(18.dp)
        )
        Spacer(Modifier.width(10.dp))
        Text(
            label,
            color = VeyronixColors.TextPrimary,
            fontSize = 12.5.sp,
            modifier = Modifier.weight(1f)
        )
        Checkbox(
            checked = checked,
            onCheckedChange = onCheckedChange,
            colors = CheckboxDefaults.colors(
                checkedColor = VeyronixColors.AccentBlue,
                uncheckedColor = VeyronixColors.TextMuted,
                checkmarkColor = Color.White
            )
        )
    }
}
