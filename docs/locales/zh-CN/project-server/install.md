# 项目服务器安装

## 使用 Docker 运行

创建包含凭据的 `project-server.env`（此账户可访问服务器上的所有项目）：

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

将 `compose.yaml` 保存在 `project-server.env` 同级目录下，然后使用 `docker compose up -d` 启动：

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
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

这会绑定到 `127.0.0.1:27486`，供本地使用或配合反向代理使用。如需通过局域网直连并启用 DNS-SD 发现，请将 `ports` 替换为 `network_mode: host`，并设置 `SHRIMPLY_PROJECT_SERVER_NAME`，以免 Docker 上报容器 ID。

## 存储

服务器将 `/data/projects.sqlite`（元数据和嵌入式文本）与 `/data/projects.sqlite.blobs/`（内容寻址媒体，由在数据库路径后追加 `.blobs` 得出）一同存储。

若要绑定挂载宿主机目录而非命名卷，请使其对容器 UID/GID `10001` 可写（例如 `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`），然后挂载到 `/data`（也可选择将第二块磁盘挂载到 `/data/projects.sqlite.blobs`）。在备份或同时移动这两个路径前，请先停止服务器。

## 配置

### 环境变量

| 变量 | 必填 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | 是 | — | 登录用户名（非空，不含 `:`）。 |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | 是 | — | 登录密码（非空）。 |
| `SHRIMPLY_PROJECT_SERVER_NAME` | 否 | 主机名 | 用于 `GET /v1`、目录和局域网发现的显示名称（最多 80 个字符）。 |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | 否 | 开启（非回环地址） | 设为 `0` 可禁用局域网 DNS-SD（`_shrimply._tcp.local.`）。 |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | 否 | 关闭 | 来自 `packaging/project-server-maintenance.py` 的 Unix 套接字路径，用于远程重启/升级。 |
| `SHRIMPLY_BUILD_GIT_HASH` | 否 | — | 由 `GET /v1` 和 `--build-info` 报告的 40 位提交 SHA（远程维护必需）。 |

### CLI 参数

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` 默认为 `0.0.0.0:27486`。
- 在 Docker 中，`DATABASE_PATH` 默认为 `/data/projects.sqlite`。
- `--version` 和 `--build-info` 会打印版本/协议元数据并退出。

## 从 Shrimply 连接

1. 在 **设置 → 服务器 → 项目服务器** 中添加服务器 URL（例如 `http://127.0.0.1:27486`）并登录（或使用 `shrimply project login`）。仅输入主机名时，会先尝试 HTTPS，再尝试端口 `27486` 上的 HTTP。
2. 从启动器[创建或打开共享项目](index.md#shared-projects)。

在反向代理后使用时，请终结 HTTPS 并将 `GET /v1`、`/shrimply.project.v4.ProjectSignIn/*` 和 `/shrimply.project.v4.ProjectService/*` 通过明文 HTTP/2 转发（剥离所有 URL 路径前缀）。

## 远程重启与升级

在 Linux Docker Compose 宿主机上运行维护管理器：

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

将 `./project-server-maintenance:/maintenance` 绑定挂载到容器中（不要挂载套接字文件本身），设置 `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock`；如果使用反向代理，还需转发 `/shrimply.project.maintenance.v1.ProjectMaintenance/*`。

| 选项 | 默认值 | 说明 |
| --- | --- | --- |
| `--compose-file` | 必填 | `compose.yaml` 的路径。 |
| `--socket` | 必填 | Unix 套接字的宿主机路径。 |
| `--service` | `shrimply-project-server` | Compose 服务名称。 |
| `--server-uid` | `10001` | 允许连接到该套接字的宿主机 UID。 |
| `--pull` | 关闭 | 每 5 分钟轮询一次镜像仓库以检查升级（否则每 15 秒检查一次本地镜像以进行重启）。 |
