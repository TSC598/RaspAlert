# RaspAlert

Raspberry Shakeのサーバー（QuakeLink）から世界の地震情報を取得し、新しい地震を地図と一覧で知らせるデスクトップアプリです。

> [!NOTE]
> 個人が制作した非公式のソフトです。Raspberry Shake, S.A.とは関係ありません。

## ダウンロード

[Releases](../../releases)からダウンロードし、展開して実行してください。インストールは不要です。

| 環境 | ファイル |
|---|---|
| Windows（x64） | `raspalert-<バージョン>-windows-x64.zip` |
| Windows（x86） | `raspalert-<バージョン>-windows-x86.zip` |
| Windows（ARM64） | `raspalert-<バージョン>-windows-arm64.zip` |
| Linux（x64） | `raspalert-<バージョン>-linux-x64.tar.gz` |
| Linux（ARM64） | `raspalert-<バージョン>-linux-arm64.tar.gz` |

Linuxで必要なもの：

- glibc 2.17以降
- X11環境では`libxkbcommon-x11`
- 音を鳴らす場合は`pw-play`、`paplay`、`aplay`のいずれか

Waylandでは、ウィンドウの前面表示と最前面表示は使えません。

## 設定ファイル

| OS | 場所 |
|---|---|
| Windows | `%APPDATA%\RaspAlert\settings.json` |
| Linux | `~/.config/RaspAlert/settings.json` |

実行ファイルと同じフォルダーに`settings.json`がある場合は、そちらを使用します。

## 読み上げ

設定の「読み上げ」に起動コマンドを登録すると、外部の読み上げソフトで地震情報を読み上げます。`{text}`は読み上げる文に、`{text_url}`はURLエンコードした文に置き換わります。

```
curl -s -o NUL "http://localhost:50080/Talk?text={text_url}"
```

<details>
<summary>動作を確認した読み上げソフト</summary>

✅ 対応　➖ 一部対応、または音声の追加が必要　❌ 文字化け

#### Windows

| ソフト | 版 | 日本語 | 英語 | 中国語 | 韓国語 | コマンドの例 |
|---|---|---|---|---|---|---|
| 棒読みちゃん（HTTP連携） | 0.1.11.0 Beta21 | ✅ | ➖ | ➖ | ➖ | `curl -s -o NUL "http://localhost:50080/Talk?text={text_url}"` |
| 棒読みちゃん（RemoteTalk） | 0.1.11.0 Beta21 | ✅ | ➖ | ❌ | ❌ | `"C:\path\RemoteTalk\RemoteTalk.exe" /T {text}` |
| AssistantSeika（SeikaSay2） | 20250113/a | ✅ | ✅ | ➖ | ➖ | `"C:\path\SeikaSay2.exe" -cid 話者番号 -t {text}` |
| AssistantSeika（HTTP） | 20250113/a | ✅ | ✅ | ➖ | ➖ | `curl -s -u ユーザーID:パスワード http://localhost:7180/PLAY2/話者番号/{text_url}` |
| Balabolkaのコマンドライン版（balcon） | 1.90 | ✅ | ✅ | ➖ | ➖ | `"C:\path\balcon.exe" -n 音声名 -t {text}` |
| eSpeak NG | 1.52.0 | ❌ | ✅ | ❌ | ❌ | `"C:\path\espeak-ng.exe" -v en {text}` |
| Piper | piper-tts 1.8.0 | ✅ | ✅ | ✅ | ✅ | `"C:\path\python.exe" -m piper -m "C:\path\ja_JP-hi_fi_captain-medium.onnx" -- {text}` |
| edge-tts（edge-playback） | 7.4.1 | ✅ | ✅ | ✅ | ✅ | `"C:\path\edge-playback.exe" --voice ja-JP-NanamiNeural --text {text}` |

#### Linux

| ソフト | 版 | 日本語 | 英語 | 中国語 | 韓国語 | コマンドの例 |
|---|---|---|---|---|---|---|
| eSpeak NG | Ubuntu 26.04のパッケージ | ➖ | ✅ | ✅ | ✅ | `espeak-ng -v ja {text}`（英語`-v en`、中国語`-v cmn`、韓国語`-v ko`） |
| Speech Dispatcher（spd-say） | Ubuntu 26.04のパッケージ | ➖ | ✅ | ✅ | ✅ | `spd-say -l ja {text}`（英語`-l en`、中国語`-l zh`、韓国語`-l ko`） |
| Piper | piper-tts 1.8.0 | ✅ | ✅ | ✅ | ✅ | `/path/venv/bin/python -m piper -m /path/ja_JP-hi_fi_captain-medium.onnx -- {text}` |
| edge-tts（edge-playback） | 7.4.1 | ✅ | ✅ | ✅ | ✅ | `env PATH=/path/venv/bin:/usr/bin:/bin edge-playback --voice ja-JP-NanamiNeural --text {text}` |
| Flite | 2.2 | ➖ | ✅ | ➖ | ➖ | `flite -t {text}` |
| Festival | 2.5.0 | ➖ | ✅ | ➖ | ➖ | `sh -c "set -f; IFS=; printf %s $1 \| festival --tts" raspalert {text}` |
| Ekho | 11.0 | ➖ | ➖ | ✅ | ➖ | `ekho -v Mandarin {text}` |

- `sh -c`などのシェルを使う場合は、`{text}`をコマンドの文字列の中に直接書かず、Festivalの例のように引数で渡してください。
- 棒読みちゃんのHTTP連携では、`127.0.0.1`ではなく`localhost`を指定してください。
- eSpeak NGの日本語音声は漢字に対応していません。
- VOICEVOX、AivisSpeech、COEIROINKは、AssistantSeikaを経由して使えます。

</details>

## ビルド

Rust 1.95以降が必要です。WindowsではVisual StudioのC++ビルドツール、LinuxではCコンパイラも必要です。

```bash
cargo build --release
```

## データの出典

- 地震情報：[Raspberry Shake, S.A.](https://raspberryshake.org/)（[doi:10.7914/SN/AM](https://doi.org/10.7914/SN/AM)）
- 地図：[Natural Earth](https://www.naturalearthdata.com/)
- プレート境界：[fraxen/tectonicplates](https://github.com/fraxen/tectonicplates)（Hugo Ahlenius、Nordpil、Peter Bird、ODC-By 1.0）
- 日本語の地域名：[LL2FERC](https://github.com/Ichihai1415/LL2FERC)（MIT）、USGS、気象庁

## クレジット

- フォント：Noto Sans CJK（SIL Open Font License 1.1）
- 検知音：[Ringtone 021](https://pixabay.com/sound-effects/ringtone-021-365652/)（Universfield、Pixabay）をもとに制作
- ロゴ：Raspberry Shake S.A.（CC BY-ND 4.0）

Raspberry Shakeの名称とロゴは、Raspberry Shake, S.A.の登録商標です。

## ライセンス

[MIT License](LICENSE)

同梱しているデータやライブラリのライセンスは[notices](notices)にあります。
