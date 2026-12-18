<div align="center">

<img src="src-tauri/icons/128x128.png" alt="BASSAPS Launcher Icon" width="96" height="96" />

# BASSAPS Launcher

**完全新規設計の BASSAPS / Honkai: Star Rail 向け Windows x64 デスクトップランチャー**  
*A clean-room desktop launcher powered by Tauri v2, Rust, React 19, Three.js, and the Grasscutters/Cultivation Apache-2.0 proxy core.*

<p>
  <a href="https://github.com/BassaPS/bassaps-launcher/releases/latest">
    <img alt="Latest Release" src="https://img.shields.io/github/v/release/BassaPS/bassaps-launcher?style=for-the-badge&color=ff6eb4&logo=github" />
  </a>
  <a href="LICENSE">
    <img alt="License GPL-3.0" src="https://img.shields.io/badge/License-GPL--3.0-7d6ef2?style=for-the-badge&logo=gnu&logoColor=white" />
  </a>
  <img alt="Platform Windows x64" src="https://img.shields.io/badge/Platform-Windows%20x64-42b3ff?style=for-the-badge&logo=windows&logoColor=white" />
  <img alt="Stack Tauri v2 + Rust + React" src="https://img.shields.io/badge/Tauri%20v2-Rust%20%2B%20React%2019-24c8db?style=for-the-badge&logo=tauri&logoColor=white" />
</p>

<p>
  <a href="https://download.bassaps.com/"><strong>Download Center</strong></a>
  &nbsp;·&nbsp;
  <a href="https://bassaps.com/">BASSAPS Portal</a>
  &nbsp;·&nbsp;
  <a href="https://docs.bassaps.com/">Documentation</a>
  &nbsp;·&nbsp;
  <a href="https://status.bassaps.com/">Service Status</a>
  &nbsp;·&nbsp;
  <a href="https://register.bassaps.com/">Account Portal</a>
  &nbsp;·&nbsp;
  <a href="https://discord.gg/qzV75FbKe">Discord</a>
</p>

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/home-dark.png" />
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/home-light.png" />
  <img alt="BASSAPS Launcher Home Hub" src="docs/screenshots/home-dark.png" width="920" />
</picture>

</div>

---

## 目次

- [スクリーンショット](#スクリーンショット)
- [主な機能](#主な機能)
- [アーキテクチャ（Mermaid）](#アーキテクチャ)
- [認証・ゲーム起動フロー（Mermaid）](#認証ゲーム起動フロー)
- [導入・使い方](#導入使い方)
- [セキュリティ設計](#セキュリティ設計)
- [開発・ソースからビルド](#開発ソースからビルド)
- [ライセンス・謝辞](#ライセンス謝辞)

---

## スクリーンショット

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/home-light.png" alt="Home Hub (Light Theme)" />
      <br />
      <strong>Home 3D Hub（ライトテーマ）</strong>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/home-dark.png" alt="Home Hub (Dark Theme)" />
      <br />
      <strong>Home 3D Hub（ダークテーマ）</strong>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/catalog-ids-dark.png" alt="4.7.x Item & ID Search" />
      <br />
      <strong>4.7.x アイテム・キャラ・遺物・マップ ID 検索（6,180 件）</strong>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/catalog-commands-light.png" alt="Command Search" />
      <br />
      <strong>権限別コマンド検索 ＆ ワンクリックコピー</strong>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/patches-dark.png" alt="HDiff/LDiff Patcher & Language Pack Manager" />
      <br />
      <strong>HDiff / LDiff / Sophon パッチ適用 ＆ 言語・ボイス管理</strong>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/home-collapsed-dark.png" alt="Collapsible Icon Sidebar" />
      <br />
      <strong>アイコンのみ折りたたみ対応サイドバー ＆ Y2K ガラスタイトルバー</strong>
    </td>
  </tr>
</table>

---

## 主な機能

| カテゴリ | 機能詳細 |
| --- | --- |
| **ローカル MITM プロキシ ＆ 起動** | [Grasscutters/Cultivation](https://github.com/Grasscutters/Cultivation) (`Apache-2.0`) 由来の `hudsucker` + `rcgen` プロキシを Tauri v2 向けに刷新。`127.0.0.1` 限定バインド、Windows システムプロキシの事前バックアップ＆終了/異常終了時の自動復元、UAC 管理者権限起動に対応。 |
| **接続先プリセット管理** | BASSAPS 標準（`http://hsr.bassaps.com:21000`）・ローカルサーバー・カスタム URL を `%APPDATA%\BASSAPS\Launcher\config.json` へアトミック保存。 |
| **Account Portal ＆ Token 認証** | ブラウザ Device Flow ログインに対応し、Bearer トークンを Windows DPAPI（`credentials.bin`）で暗号化保管。ログイン済みの場合、リダイレクト先ログイン `POST` API 限定で `X-Bassaps-Launcher-Token` を自動付与。 |
| **コマンド検索 ＆ 4.7.x ID 検索** | 4.7.x 準拠の 6,180 件（キャラ / 光円錐 / アイテム・素材 / 遺物 / 壁紙・アイコン / マップ / 敵）を日本語・英語・ID で即時検索。数量・Lv・凸・昇格を指定して `/give` 等をワンクリックコピー。サーバー設定系・アカウント管理系コマンドは安全のため検索対象外。 |
| **SRTools ローカルリレー** | `127.0.0.1` 上の `axum` リレーで `/sr-tools`・`/sr-tools-export`・`/builds-only` 系のみを厳格に中継（CORS / Private Network Access 対応、それ以外のパスは `404`）。メインの外部ツールとして [SRTools (Punklorde)](https://srtools.punklorde.org/) を統合。 |
| **HDiff / LDiff / Sophon パッチ適用** | 純 Rust（`hdiffpatch-rs` + `sevenz-rust2` + `zip` + `SophonPatchProto` デコーダ）で `.zip` / `.7z` 差分アーカイブ、`hdifffiles.txt` / `deletefiles.txt`、Sophon `ldiff` マニフェスト、単体 `.hdiff` / `.ldiff` / `HDIFF19` を外部バイナリなしで適用。パストラバーサル防御・MD5 検証・自動バックアップ＆1クリックロールバック対応。 |
| **言語・ボイスパッチ管理** | `StarRail_Data` 内のボイスパック（日本語 / English / 中文 / 한국어）と `Persistent/DesignData` テキスト言語パックを自動検出し、アクティブ音声切替や `.zip` / `.7z` / フォルダ形式の言語・ボイスパッチ適用（ロールバック対応）を実行可能。 |
| **SHA-256 検証付き自動更新** | 起動時（および待機時 6 時間ごと）・About 画面から Download Center / GitHub Releases の最新版を自動確認。リリースノート表示・更新方式（NSIS インストーラー / ポータブル ZIP）切替・必須 SHA-256 照合・失敗時ロールバックに対応。 |
| **お知らせ・稼働状況・共通導線** | BASSAPS 運営告知・HoYoLAB 公式スターレイルお知らせ（検証済み画像プロキシ）、Service Status、Download Center 最新版確認、日本語/英語切替、ライト/ダーク/OS 連動テーマを統合。 |

---

## アーキテクチャ

```mermaid
flowchart TB
    subgraph UI["Desktop UI (WebView2 · React 19 · TypeScript · Three.js)"]
        Home["Home 3D Hub & Launch Dock"]
        Catalog["Command & 4.7.x ID Lookup (6,180 entries)"]
        News["BASSAPS & HoYoLAB News"]
        Tools["SRTools Relay & Settings"]
    end

    subgraph Core["Tauri v2 Rust Core (src-tauri)"]
        IPC["Tauri IPC Commands & Link Policy"]
        Session["Session State Machine & UAC Launcher"]
        Proxy["Local MITM Proxy (127.0.0.1 · hudsucker + rcgen)"]
        SysProxy["Windows System Proxy Backup & Restore"]
        Relay["SRTools Loopback Relay (127.0.0.1 · axum)"]
        Vault["Windows DPAPI Credential Vault"]
        Clients["Platform HTTP Clients (rustls · bounded I/O)"]
    end

    subgraph External["BASSAPS Platform & External APIs"]
        GameSrv["BASSAPS Game Server (hsr.bassaps.com:21000)"]
        Register["Account Portal (register.bassaps.com)"]
        Status["Service Status (status.bassaps.com)"]
        Download["Download Center (download.bassaps.com)"]
        HoYoLAB["HoYoLAB Official News API"]
    end

    UI <--> IPC
    IPC --> Session
    IPC --> Relay
    IPC --> Clients
    Session --> Proxy
    Session --> SysProxy
    Session --> Vault
    Clients --> Vault

    Proxy -->|"Game domains + Login POST Token"| GameSrv
    Relay -->|"/sr-tools, /sr-tools-export, /builds-only"| GameSrv
    Clients -->|"Device Flow & Notices"| Register
    Clients -->|"Status Snapshot"| Status
    Clients -->|"Latest Release & SHA-256 Auto-Update"| Download
    Clients -->|"Official HSR News & Images"| HoYoLAB
```

---

## 認証・ゲーム起動フロー

```mermaid
sequenceDiagram
    actor User as ユーザー
    participant Launcher as BASSAPS Launcher (Rust)
    participant Vault as Windows DPAPI Vault
    participant Portal as register.bassaps.com
    participant Game as StarRail.exe
    participant Server as hsr.bassaps.com:21000

    rect rgb(125, 110, 242, 0.10)
        Note over User,Portal: 1. Account Portal ログイン（Device Flow）
        User->>Launcher: ログイン開始
        Launcher->>Portal: POST /api/launcher/device/code
        Portal-->>Launcher: user_code & verification_uri
        User->>Portal: ブラウザで承認
        Launcher->>Portal: POST /api/launcher/device/token
        Portal-->>Launcher: Bearer Token (64-hex) + Profile
        Launcher->>Vault: CryptProtectData で暗号化保存
    end

    rect rgb(66, 179, 255, 0.10)
        Note over User,Server: 2. プロキシ起動・ゲーム接続・自動復元
        User->>Launcher: ゲーム開始
        Launcher->>Launcher: ローカル CA 確認 & 既存システムプロキシをバックアップ
        Launcher->>Launcher: 127.0.0.1 MITM プロキシ起動 & システムプロキシ有効化
        Launcher->>Game: UAC 権限で StarRail.exe 起動・プロセス監視
        Game->>Launcher: ゲームログイン POST (対象ドメイン)
        Launcher->>Vault: トークン参照（フロントエンド非経由）
        Launcher->>Server: リダイレクト転送 + X-Bassaps-Launcher-Token 付与
        Server-->>Game: 認証成功レスポンス
        Game-->>Launcher: ゲームプロセス終了検知
        Launcher->>Launcher: プロキシ停止 & バックアップからシステムプロキシ自動復元
    end
```

---

## 導入・使い方

> [!IMPORTANT]
> 本ランチャーは Windows x64 専用です。ローカル CA 証明書登録・システムプロキシ制御・ゲームクライアント起動のため、起動時に Windows の **管理者権限（UAC）** を要求します。

### インストーラー版（おすすめ）

1. [Download Center](https://download.bassaps.com/) または [GitHub Releases](https://github.com/BassaPS/bassaps-launcher/releases/latest) から `BASSAPSLauncher-<version>-windows-x64-setup.exe` をダウンロードします。
2. インストーラーを実行し、言語（日本語 / English）と GPL-3.0 ライセンスを確認してインストールします。
3. スタートメニューまたはデスクトップから **BASSAPS Launcher** を起動し、UAC プロンプトを承認します。
4. ランチャー内で `StarRail.exe` を選択し、初回のみローカル CA 証明書を登録してゲームを開始します。

### ポータブル ZIP 版

1. [GitHub Releases](https://github.com/BassaPS/bassaps-launcher/releases/latest) から `BASSAPSLauncher-<version>-windows-x64.zip` をダウンロードします。
2. 必要に応じて PowerShell で `SHA256SUMS.txt` とハッシュを照合します：
   ```powershell
   Get-FileHash -Algorithm SHA256 -LiteralPath .\BASSAPSLauncher-1.1.0-windows-x64.zip
   ```
3. ZIP 内のすべてのファイルを任意のフォルダーへ**完全に展開**します（ZIP 内から直接起動しないでください）。
4. `BASSAPSLauncher.exe` を起動し、UAC プロンプトを確認のうえ承認します。

> [!NOTE]
> - ゲームクライアント本体・サーバーデータ・個人設定はインストーラーおよび配布 ZIP に含まれていません。
> - 新しいバージョンが公開されるとタイトルバーに更新バッジが表示され、About 画面から **SHA-256 検証付きの自動更新**（インストーラー起動またはポータブル ZIP 自動差し替え）を実行できます（自動確認は設定で ON/OFF 可能）。

---

## セキュリティ設計

| 領域 | 対策 |
| --- | --- |
| **認証トークン保護** | Account Portal の Bearer トークンは Windows DPAPI (`CryptProtectData`) で暗号化保存し、React / WebView2 側へは一切渡しません。 |
| **`X-Bassaps-Launcher-Token` 保護** | 付与対象をリダイレクト先の特定ログイン `POST` API のみに限定。クライアント由来ヘッダーは事前除去し、`GET` やテレメトリ送信には付与しません。標準では `*.bassaps.com` / ループバックのみ送信許可。 |
| **ループバック限定バインド** | MITM プロキシおよび SRTools リレーは常に `127.0.0.1` のみにバインドし、LAN/外部へ公開しません。 |
| **システムプロキシ自動復元** | 起動前の Windows プロキシ設定をスナップショット保存し、通常終了・異常終了・次回起動時のクラッシュリカバリで元の設定へ復元します。 |
| **外部リンク & 画像検証** | すべての外部 URL・ニュース記事・画像取得は Rust 側で HTTPS 許可リスト・リダイレクト抑止・マジックバイト検証・サイズ上限を強制します。 |
| **検証済み自動更新** | 更新ファイルのダウンロード元を `github.com/BassaPS/bassaps-launcher/releases/download/`（GitHub CDN HTTPS リダイレクトのみ）へ限定し、120 MiB 上限・必須 SHA-256 照合・Zip-Slip 防御・失敗時ロールバックを強制します。ゲーム実行中は更新をブロックします。 |
| **コマンド検索の安全境界** | サーバー設定系・アカウント/権限管理系コマンドはランチャーのコマンド検索対象から恒久除外しています。 |

---

## 開発・ソースからビルド

### 必要環境

- **Windows 10 / 11 (x64)**
- **Node.js 22+** (`npm`)
- **Rust stable**（[rust-toolchain.toml](rust-toolchain.toml)）
- **Microsoft Edge WebView2 Runtime** & Visual Studio C++ Build Tools

### ビルド・検証コマンド

```powershell
# 依存インストール & フロントエンド検証
npm.cmd ci
npm.cmd run lint
npm.cmd run test
npm.cmd run build

# Rust バックエンド単体テスト & Clippy
Push-Location src-tauri
cargo test
cargo clippy --all-targets -- -D warnings
Pop-Location

# リリース版 EXE & Windows NSIS インストーラーをビルド（requireAdministrator マニフェスト埋め込み）
npm.cmd run tauri -- build --bundles nsis
```

<details>
<summary><strong>ディレクトリ構成を表示</strong></summary>

```text
bassaps-launcher/
├── LICENSE                      # GNU General Public License v3.0
├── LICENSES/APACHE-2.0.txt      # Apache License 2.0 (Cultivation 由来コンポーネント用)
├── NOTICE                       # 帰属表記・変更記録（Apache-2.0 §4 準拠）
├── docs/screenshots/            # README 用 UI スクリーンショット
├── public/bassaps/              # BASSAPS Design System スナップショット & SIL OFL フォント
├── src/
│   ├── components/              # Titlebar, Sidebar, StarRailStage (Three.js), StatusCard, Modals
│   ├── data/                    # 4.7.x ID カタログ & 権限別コマンドカタログ
│   ├── lib/                     # IPC, i18n, 検索ロジック, デスクトップガード
│   ├── pages/                   # Home, Catalog (コマンド・ID), News, Guide, Tools, About
│   └── styles/                  # Y2K Pop / Soft Pop デザインスタイル
└── src-tauri/
    ├── app.manifest             # Windows UAC requireAdministrator マニフェスト（release 限定）
    └── src/
        ├── core/                # proxy.rs (Cultivation 由来), process.rs, admin.rs, srtools_relay.rs, patcher.rs, language_patch.rs
        ├── platform/            # account.rs, news.rs (BASSAPS + HoYoLAB), releases.rs, status.rs, updater.rs
        ├── security/            # link_policy.rs (厳格 HTTPS 許可リスト)
        └── storage/             # config.rs (アトミック JSON), vault.rs (Windows DPAPI)
```

</details>

---

## ライセンス・謝辞

- **BASSAPS Launcher**: **GNU General Public License v3.0 (`GPL-3.0-only`)** — 詳細は [LICENSE](LICENSE) をご確認ください。
- **コア接続コンポーネント**: [Grasscutters/Cultivation](https://github.com/Grasscutters/Cultivation)（**Apache License 2.0**）の MITM プロキシ・CA・システムプロキシ・起動制御アーキテクチャを引用・強化しています。著作権表記・変更内容の記録・ライセンス全文は [NOTICE](NOTICE) および [LICENSES/APACHE-2.0.txt](LICENSES/APACHE-2.0.txt) をご確認ください。
- **関連リポジトリ**: [BassaPS/LunarCore-Open](https://github.com/BassaPS/LunarCore-Open)（BASSAPS 本番サーバー対応ソースコード・GNU AGPL-3.0）
- **主な使用ライブラリ**: Tauri v2, React 19, Three.js, Lucide Icons, `hudsucker`, `rcgen`, `axum`, `reqwest`, `rustls`, `TwintailTeam/hdiffpatch-rs` (`sisong/HDiffPatch` MIT), `sevenz-rust2` (`Apache-2.0`), `zstd`（同梱フォントは SIL OFL 1.1、詳細は `public/bassaps/licenses/` を参照）
