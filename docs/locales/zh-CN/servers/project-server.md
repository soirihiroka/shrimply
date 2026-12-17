# 项目服务器

在本地或远程机器上托管共享 Shrimply 项目、修订历史、同步媒体和实时采集会话
（默认端口 `27486`）。

## 使用 Docker Compose 运行

创建包含凭据的 `project-server.env`（此账号可访问服务器上的所有项目）：

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

将 `compose.yaml` 保存在 `project-server.env` 同级目录，并使用
`docker compose up -d` 启动容器：

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

此配置绑定到 `127.0.0.1:27486`，适用于本地访问或反向代理。若要直接通过局域网访问并启用
DNS-SD 自动发现，请将 `ports` 替换为 `network_mode: host`，并设置
`SHRIMPLY_PROJECT_SERVER_NAME`，以免 Docker 广播容器 ID。

## 连接 Shrimply

1. 打开 **设置 → 服务器 → 项目服务器**，添加服务器 URL（如
   `http://127.0.0.1:27486`）并登录，或通过 [CLI](../editor/cli.md) 运行
   `shrimply project login`。不含协议的主机名会先尝试 HTTPS，再尝试 `27486`
   端口的 HTTP。
2. 新建项目时在 **位置** 中选择该服务器，或从启动器打开已有的共享项目。

位于反向代理后时，请在代理处终结 HTTPS，并通过明文 HTTP/2 转发 `GET /v1`、
`/shrimply.project.v4.ProjectSignIn/*` 与
`/shrimply.project.v4.ProjectService/*`，同时剥离任何 URL 路径前缀。

## 共享项目与版本历史

协作者各自保持独立的播放头和选区。互不重叠的编辑会自动合并到最新修订版；
主动编辑需要保持与服务器的连接。

- 使用 **另存为** 可导出独立的 `.shrimp` 文件及其相邻的 `.media` 文件夹
  （请将两者一并移动）。
- 在将 [Blender](../editor/integrations/blender.md) 和
  [Manim](../editor/integrations/manim.md) 场景添加到共享项目前，请先将其渲染为媒体文件。
- **设置 → 缓存 → 清除** 会删除本地下载的媒体和已固定的远程 Ebi 资源，而不会影响服务器存储。

### CLI 版本历史

请同步升级 Shrimply 和项目服务器。在 CLI 中使用 `SERVER_URL#PROJECT_UUID`
指定共享项目：

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

去掉 `--dry-run` 即可将恢复的修订版发布为新的最新提交（若在此期间有更新的编辑写入，
`--expected-head` 会中止操作）。

### 嵌入式项目文本文件

项目可以在区分大小写的路径下嵌入脚本和文本数据：

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

嵌入式 Ebi 脚本会在项目文件树内解析相对导入，共享 Ebi 脚本获取的远程 HTTP 资源会固定在
服务器上供所有协作者使用。

## 存储、配置与升级

容器将 `/data/projects.sqlite` 与 `/data/projects.sqlite.blobs/` 一并存储。
若要绑定挂载宿主机目录而非命名卷，请确保目录对 UID/GID `10001` 可写（例如执行
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`）并挂载到 `/data`。
备份或一并迁移这两个路径前，请先停止服务器。

### 环境变量与 CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` 默认为 `0.0.0.0:27486`；在 Docker 中 `DATABASE_PATH` 默认为
`/data/projects.sqlite`（`--version` 和 `--build-info` 会打印版本元数据后退出）。

| 变量 | 必需 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | 是 | 无 | 登录用户名（非空，不可包含 `:`）。 |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | 是 | 无 | 登录密码（非空）。 |
| `SHRIMPLY_PROJECT_SERVER_NAME` | 否 | 主机名 | 目录与局域网发现的显示名称（最多 80 个字符）。 |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | 否 | 开启（非回环地址） | 设为 `0` 可禁用局域网 DNS-SD（`_shrimply._tcp.local.`）。 |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | 否 | 关闭 | 来自 `packaging/project-server-maintenance.py` 的 Unix 套接字路径，用于远程重启与升级。 |
| `SHRIMPLY_BUILD_GIT_HASH` | 否 | 无 | 远程维护校验所需的 40 位提交 SHA。 |

### 远程重启与升级

在运行 Docker Compose 的 Linux 宿主机上，在 Compose 旁启动维护管理器：

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

将 `./project-server-maintenance:/maintenance` 绑定挂载到容器中（挂载目录本身，
不要直接挂载套接字文件），设置
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`；若使用
反向代理，还需转发 `/shrimply.project.maintenance.v1.ProjectMaintenance/*`。

| 选项 | 默认值 | 说明 |
| --- | --- | --- |
| `--compose-file` | 必需 | `compose.yaml` 的路径。 |
| `--socket` | 必需 | Unix 套接字的宿主机路径。 |
| `--service` | `shrimply-project-server` | Compose 服务名称。 |
| `--server-uid` | `10001` | 允许连接到套接字的宿主机 UID。 |
| `--pull` | 关闭 | 每 5 分钟轮询一次镜像仓库以检查升级（否则每 15 秒检查本地镜像以执行重启）。 |
