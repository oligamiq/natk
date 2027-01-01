# 1. 開発環境と最初のプログラム

**この章の目標：** `.nk` ファイルを作り、プログラムを実行する。

## 1.1 Natk を実行する

インストール済みの Natk CLI を確認する。

```sh
natk --version
natk --help
```

以降、既存 Natk checkout のルートから実行する。

## 1.2 最初の関数

```nk
{{#include ../examples/return-value.nk}}
```

```sh
natk run book/examples/return-value.nk
# 42
```

`fn` は関数、`main` はプログラムの入口、`-> u64` は符号なし64ビット整数を返すことを示す。`return` は値を返す。実行ツールが返却値42を表示している。本当に外部へ文字列を出力する方法は第11章で扱う。

```sh
natk check book/examples/return-value.nk
```

`check` は実行せずに検査し、`run` はコンパイルして実行する。

**演習 1：** 別ファイルにコピーし、42を73に変更して実行する。

後半の初版ホスト教材を旧例示ランナーで再現する場合は、[付録Cの再現手順](status.md#旧初版の詳細な実行例を再現する)を参照する。入門の第1〜5章には不要である。
