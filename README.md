# BASSAPS Launcher (`BassaPS/bassaps-launcher`)

完全新規設計の **BASSAPS / Honkai: Star Rail** 向け Windows x64 デスクトップランチャーです。  
**Tauri v2 (Rust)**、**React 19 + TypeScript**、**Three.js**、および **BASSAPS Design System** で構築されています。

## ライセンスと帰属表記

- **ライセンス**: **GNU General Public License v3.0 (GPL-3.0)** — 全文は [LICENSE](LICENSE) をご確認ください。
- **コア接続エンジン**: [Grasscutters/Cultivation](https://github.com/Grasscutters/Cultivation)（**Apache License 2.0**）を引用・強化しています（ローカル HTTP/HTTPS MITM プロキシ・ローカル CA 証明書登録・Windows システムプロキシ自動バックアップ＆復元・管理者権限起動）。変更点の記録および Apache-2.0 全文は [NOTICE](NOTICE) および [LICENSES/APACHE-2.0.txt](LICENSES/APACHE-2.0.txt) に同梱しています。
- **デザインシステム & フォント**: `public/bassaps/` に SIL OFL 1.1 フォント（Space Grotesk / Fredoka / M PLUS Rounded 1c / JetBrains Mono）および各種サードパーティ表記を同梱しています。

## 主な機能

- **ローカル MITM プロキシ ＆ ゲーム起動**: `127.0.0.1` 限定バインド、動的ポート対応、Windows システムプロキシの事前バックアップ＆終了時/クラッシュ時自動復元、UAC 管理者権限での自動起動に対応。
- **サーバー接続先プリセット**: BASSAPS 標準（`http://hsr.bassaps.com:21000`）、ローカルサーバー、カスタム URL を `%APPDATA%\BASSAPS\Launcher\config.json` へアトミック保存。
- **Account Portal 連携 ＆ `X-Bassaps-Launcher-Token`**: ブラウザ経由の Device Flow 認証＋Windows DPAPI 暗号化トークン保管。ログイン済み時はリダイレクト先ログイン POST API 限定で `X-Bassaps-Launcher-Token` を自動付与。
- **コマンド検索 ＆ 4.7.x アイテム・ID 検索**: 6,180 件のキャラ・光円錐・アイテム・遺物・壁紙・マップ・敵 ID の高速検索＆ワンクリック `/give` コピー、および権限別コマンド早見表（サーバー設定・アカウント系コマンド除外）を内蔵。
- **SRTools ローカルリレー**: `127.0.0.1` 限定で `/sr-tools` および `/sr-tools-export` のみ中継する安全なループバックリレー。
- **お知らせ ＆ 稼働状況 ＆ 配布確認**: BASSAPS 運営告知・HoYoLAB 公式スターレイルお知らせ（検証済み画像プロキシ）、Service Status、Download Center 最新版確認、共通 6 サービス導線を統合。

## 開発・ビルド手順

```powershell
# 依存インストール & フロントエンド検証
npm.cmd ci
npm.cmd run lint
npm.cmd run test
npm.cmd run build

# Rust バックエンドテスト & Clippy
Push-Location src-tauri
cargo test
cargo clippy --all-targets -- -D warnings
Pop-Location

# Windows x64 リリース EXE ビルド
npm.cmd run tauri -- build --no-bundle
```

## リリースと公式リンク

- GitHub Releases: https://github.com/BassaPS/bassaps-launcher/releases
- Download Center: https://download.bassaps.com/
- BASSAPS Portal: https://bassaps.com/
- Documentation: https://docs.bassaps.com/
