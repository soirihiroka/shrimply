# 工作原理

`shrimply-project-server` 通过基于 HTTP/2 的 gRPC（协议 6，默认端口 `27486`）托管共享的 Shrimply 项目、修订历史、内容寻址媒体以及实时采集会话。

- **`GET /v1`** 报告协议版本、构建版本、Git 修订号和服务器名称，用于在登录前执行兼容性检查。
- **局域网发现** 会在非回环地址上通过 DNS-SD 广播 `_shrimply._tcp.local.`，除非设置了 `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`。
- **存储** 将元数据、修订记录和嵌入式文本文件保存在单个 SQLite 数据库中，并将去重后的二进制媒体存储在 `<database>.blobs/<sha256>` 中（支持断点续传分块上传、字节范围读取、共享波形峰值）。**清除缓存** 会移除本地已下载的媒体和 Ebi 资源。

## 共享项目

创建项目时在 **位置** 下选择您的[项目服务器](install.md)，或从启动器打开现有的共享项目。协作者各自保留独立的播放头和选区；互不重叠的编辑会合并到最新修订版上，而进行实时编辑时需要保持与服务器的连接。

使用 **另存为** 可导出本地 `.shrimp` 文件及相邻的 `.media` 文件夹（移动时请将两者一并移动）。请先将 Blender 和 Manim 源文件渲染为媒体，再将其导入共享项目。服务器还会按需在已连接的主机之间中继共享的实时采集流和远程录制。

## 版本历史

每次发布编辑都会创建一个修订版。请同步升级 Shrimply 和项目服务器。在 CLI 中使用 `SERVER_URL#PROJECT_UUID` 指定共享项目：

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

去掉 `--dry-run` 可将恢复的修订版作为新的头部提交发布（若期间有更新的编辑到达，`--expected-head` 会拒绝恢复）。

## 项目文本文件

项目可在区分大小写的路径下嵌入脚本和文本数据（最多 512 个文件，单个上限 256 KiB，总计上限 2 MiB）。摘要校验可防止过期写入覆盖并发编辑：

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

嵌入的 Ebi 脚本会在项目文件树内解析相对导入；共享 Ebi 脚本获取的远程 HTTP 资源会固定存储在服务器上，供所有协作者使用。
