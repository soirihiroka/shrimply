# 運算伺服器開發

需要 Python 3.14 與 `uv`。請在儲存庫根目錄執行：

```console
$ make dev-compute-server
$ make compute-server-check
```

## 建置 Docker 映像檔

```console
$ docker build -t shrimply-compute:local compute-server
```

若要建置 CUDA 13.0 版本，請傳入 `--build-arg CUDA_VERSION=13.0`。關於 HTTP/MessagePack API，請參閱[運作原理](index.md)。
