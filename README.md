# Veyronix

> Criado e assinado por **resenhadev**

Acesso remoto multiplataforma desenvolvido em **Rust** para **Linux**, **Windows** e **Android (APK)**, sob a licença [MIT + No Capture License (MITNC-1.1)](LICENSE).

## Recursos Principais
- **Criptografia de ponta a ponta (E2E)**: identidade `Ed25519` (ID de 9 dígitos via `BLAKE3`), troca de chaves efêmera `X25519` autenticada, cifra de sessão `ChaCha20-Poly1305` AEAD, hash `Argon2id` para acesso não supervisionado e **fixação de chave pública (`Ed25519` pinning)** contra MITM.
- **Popup de Solicitação de Acesso**: exibe nome do dispositivo, IP, ID e permissões granulares (*Acesso de Adm*, *Acesso Normal* ou *Negar Acesso*, áudio, clipboard, arquivos e janelas).
- **Conexão automática para dispositivos confiáveis**: opção por contato para conectar sem pedir permissão, sempre em modo **Normal (sem direitos de Adm)** com aviso discreto.
- **Sessão remota completa**: vídeo com XOR-delta + `LZ4`, mouse, scroll, teclado completo (Linux X11 + Windows `SendInput`), transferência de arquivos criptografada (botão + arrastar e soltar) e **Relay automático por ID de 9 dígitos**.

## Arquitetura
- `crates/veyronix-proto`: identidade `Ed25519`, handshake `X25519`, `ChaCha20-Poly1305`, `Argon2id`, protocolo de mensagens.
- `crates/veyronix-media`: codificador/decodificador RGBA8 em Rust puro com XOR-delta + `lz4_flex`.
- `crates/veyronix-net`: framing assíncrono Tokio (`7070`), descoberta LAN UDP (`6568`) e servidor Relay pareado por ID.
- `crates/veyronix-platform`: Linux (`x11rb` + `XTest`), Windows (`BitBlt` + `SendInput`), clipboard (`arboard`).
- `crates/veyronix-android-jni`: biblioteca nativa JNI (`cdylib`) para Android (`arm64-v8a` e `x86_64`).
- `apps/veyronix-desktop`: aplicativo desktop moderno (`eframe`/`egui`) + CLI (`--service`, `--relay`, `--get-id`, `--connect`).
- `apps/veyronix-android`: aplicativo Android em Kotlin + Jetpack Compose com Lets Icons.

## Compilação

### Linux / Windows Desktop
```bash
cargo test --workspace
cargo build --release -p veyronix-desktop
```

### Cross-compile Windows x64 (via `cargo-xwin`)
```bash
cargo xwin build --release -p veyronix-desktop --target x86_64-pc-windows-msvc
```

### Android APK
```bash
cargo build --release -p veyronix-android-jni --target aarch64-linux-android
cargo build --release -p veyronix-android-jni --target x86_64-linux-android
cd apps/veyronix-android && gradle assembleDebug
```

## Licença e Autoria
Copyright (c) 2026 **resenhadev** — [MIT + No Capture License (MITNC-1.1)](LICENSE).
