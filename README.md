<div align="center">

# Veyronix

**Acesso remoto multiplataforma, seguro e em Rust — Linux, Windows e Android.**

[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Plataformas](https://img.shields.io/badge/plataformas-Linux%20%7C%20Windows%20%7C%20Android-informational)](#-requisitos)
[![Licença](https://img.shields.io/badge/licença-MITNC--1.1-blue)](LICENSE)

Criado e assinado por **resenhadev**
</div>

## 📖 Sobre o projeto

O **Veyronix** é uma solução de **acesso remoto** escrita em **Rust**, com aplicativos para **Linux**, **Windows** e **Android (APK)**. Cada dispositivo recebe uma identidade criptográfica própria e um **ID de 9 dígitos**; as sessões são protegidas por criptografia de ponta a ponta (E2E), e o acesso pode ser concedido com popup de confirmação e permissões granulares ou automatizado para dispositivos confiáveis.

O projeto é organizado como um *workspace* Rust com bibliotecas reutilizáveis (`crates/`) e aplicativos (`apps/`), além de um servidor **relay** opcional para conectar dispositivos fora da mesma rede local.

## 📑 Índice

- [Recursos](#-recursos)
- [Arquitetura](#-arquitetura)
- [Requisitos](#-requisitos)
- [Compilação](#-compilação)
- [Uso](#-uso)
- [Atualizações](#-atualizações)
- [Estrutura do repositório](#-estrutura-do-repositório)
- [Segurança](#-segurança)
- [Licença e autoria](#-licença-e-autoria)

## ✨ Recursos

### 🔐 Segurança e criptografia

- **Identidade `Ed25519`** com ID de 9 dígitos derivado via `BLAKE3`.
- **Troca de chaves efêmera `X25519`** autenticada.
- **Cifra de sessão `ChaCha20-Poly1305`** (AEAD) para todo o tráfego da sessão.
- **`Argon2id`** para proteção de acesso não supervisionado.
- **Fixação de chave pública (`Ed25519` pinning)** contra ataques de *man-in-the-middle*.

### 🛡️ Controle de acesso

- **Popup de solicitação de acesso** exibindo nome do dispositivo, IP, ID e permissões.
- **Permissões granulares:** `Acesso de Adm`, `Acesso Normal` ou `Negar Acesso`, com controle individual de áudio, clipboard, arquivos e janelas.
- **Dispositivos confiáveis:** opção por contato para conectar automaticamente sem pedir permissão, sempre em modo **Normal (sem direitos de Adm)** e com aviso discreto.

### 🖥️ Sessão remota completa

- **Vídeo** com compressão XOR-delta + `LZ4`.
- **Mouse, scroll e teclado completo** (Linux X11 e Windows `SendInput`).
- **Transferência de arquivos criptografada** por botão ou arrastar e soltar.
- **Relay automático por ID de 9 dígitos** para conexões entre redes diferentes.

### 🌐 Rede e atualizações

- Comunicação via TCP na porta padrão `7070` (configurável).
- Descoberta de dispositivos na mesma rede local via UDP (`6568`).
- Servidor **relay** próprio, pareado por ID.
- **Atualização automática** via GitHub Releases para desktop e Android.

## 🏗️ Arquitetura

| Componente | Papel |
|---|---|
| `crates/veyronix-proto` | Identidade `Ed25519`, handshake `X25519`, `ChaCha20-Poly1305`, `Argon2id` e definição do protocolo de mensagens |
| `crates/veyronix-media` | Codificador/decodificador RGBA8 em Rust puro com XOR-delta + `lz4_flex` |
| `crates/veyronix-net` | Framing assíncrono com Tokio (`7070`), descoberta LAN via UDP (`6568`) e servidor Relay pareado por ID |
| `crates/veyronix-platform` | Captura e entrada: Linux (`x11rb` + `XTest`), Windows (`BitBlt` + `SendInput`) e clipboard (`arboard`) |
| `crates/veyronix-android-jni` | Biblioteca nativa JNI (`cdylib`) para Android (`arm64-v8a` e `x86_64`) |
| `apps/veyronix-desktop` | Aplicativo desktop (`eframe`/`egui`) + CLI com modos de serviço, relay e conexão direta |
| `apps/veyronix-android` | Aplicativo Android em Kotlin + Jetpack Compose (com Lets Icons) |

## ✅ Requisitos

- **Rust** (edition 2021) e **Cargo** — instale via [rustup](https://rustup.rs/)
- **Linux:** ambiente gráfico X11 e bibliotecas de desenvolvimento correspondentes (`x11rb`/`XTest`)
- **Windows:** toolchain MSVC do Rust
- **Android:** Android SDK/NDK, Gradle e os alvos Rust `aarch64-linux-android` e `x86_64-linux-android`
- **Cross-compile Windows x64 a partir de Linux/macOS:** `cargo-xwin`

## 🔨 Compilação

### Testes

```bash
cargo test --workspace
```

### Desktop (Linux / Windows)

```bash
cargo build --release -p veyronix-desktop
```

Para rodar diretamente em desenvolvimento:

```bash
cargo run --release -p veyronix-desktop
```

### Cross-compile Windows x64 (via `cargo-xwin`)

```bash
cargo xwin build --release -p veyronix-desktop --target x86_64-pc-windows-msvc
```

### Android (APK)

```bash
# Adicione os alvos, se ainda não tiver:
rustup target add aarch64-linux-android x86_64-linux-android

cargo build --release -p veyronix-android-jni --target aarch64-linux-android
cargo build --release -p veyronix-android-jni --target x86_64-linux-android

cd apps/veyronix-android && gradle assembleDebug
```

## 🚀 Uso

### Aplicativo gráfico

Abra o `veyronix-desktop` (ou o app Android). O ID de 9 dígitos do dispositivo aparece na interface; para conectar a outro computador, informe o ID ou o endereço e aprove ou recuse a solicitação de acesso no dispositivo de destino.

### Linha de comando (desktop)

| Opção | Descrição |
|---|---|
| `--get-id` | Exibe o ID de 9 dígitos deste dispositivo e encerra |
| `--service` | Executa o host em segundo plano, sem interface gráfica |
| `--relay <ENDERECO>` | Inicia um servidor relay TCP no endereço informado (ex.: `0.0.0.0:7071`) |
| `--connect <HOST:PORTA>` | Conecta-se imediatamente ao host remoto informado |
| `--with-password <SENHA>` | Senha opcional usada junto com `--connect` |
| `--port <PORTA>` | Sobrescreve a porta de escuta do host (padrão: `7070`) |

Exemplos:

```bash
# Mostrar o ID do dispositivo
cargo run --release -p veyronix-desktop -- --get-id

# Rodar como serviço de host em segundo plano
cargo run --release -p veyronix-desktop -- --service

# Conectar-se a um host remoto
cargo run --release -p veyronix-desktop -- --connect 192.168.1.20:7070

# Iniciar um servidor relay
cargo run --release -p veyronix-desktop -- --relay 0.0.0.0:7071

# Usar outra porta de escuta
cargo run --release -p veyronix-desktop -- --port 8080
```

## 🔄 Atualizações

O aplicativo desktop consulta a API de Releases do GitHub (`resenhadev123321/veyronix/releases/latest`) e baixa o binário correspondente à plataforma (`Veyronix-windows-x64.exe` ou `Veyronix-linux-x64`). No Android, o `GitHubUpdater` verifica a mesma release e baixa o APK mais recente. O estado da atualização é exibido na própria interface.

## 📂 Estrutura do repositório

```text
veyronix/
├── Cargo.toml                  # Workspace Rust e dependências compartilhadas
├── apps/
│   ├── veyronix-desktop/       # App desktop (eframe/egui) + CLI
│   └── veyronix-android/       # App Android (Kotlin + Jetpack Compose)
├── crates/
│   ├── veyronix-proto/         # Identidade, criptografia e protocolo
│   ├── veyronix-media/         # Codec de vídeo RGBA8 (XOR-delta + LZ4)
│   ├── veyronix-net/           # TCP, descoberta LAN e relay
│   ├── veyronix-platform/      # Captura/entrada Linux e Windows
│   └── veyronix-android-jni/   # Ponte JNI para Android
├── assets/lets-icons/          # Ícones SVG (Lets Icons)
└── LICENSE                     # MIT + No Capture License (MITNC-1.1)
```

## 🔒 Segurança

- Toda sessão é autenticada com a identidade `Ed25519` do dispositivo; confira o ID e, quando possível, fixe a chave pública do contato.
- O modo de **acesso automático** para contatos confiáveis nunca concede privilégios de administrador.
- Permissões de áudio, clipboard, arquivos e janelas podem ser negadas individualmente no popup de solicitação.
- Para conexões fora da rede local, use um servidor relay confiável ou uma VPN/rede privada.

## 📄 Licença e autoria

Copyright (c) 2026 **resenhadev** — distribuído sob a **MIT + No Capture License (MITNC-1.1)** (`SPDX-License-Identifier: LicenseRef-MITNC-1.1`), baseada em [the-shop/mitnc](https://github.com/the-shop/mitnc). Veja o texto completo em [LICENSE](LICENSE).
