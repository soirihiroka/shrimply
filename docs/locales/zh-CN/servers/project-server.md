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

桌面数据库和共享项目使用相同的历史记录图。在编辑器中打开**项目设置 → 历史记录**，或在启动器中打开**属性 → 历史记录**。图表显示所有分支，最新修订版位于最上方。每个圆点代表一个修订版，沿彩色线条向下可查看分支起点。**HEAD** 标记当前打开的分支，星标标记默认分支。

选中某个修订版可在图表下方查看其说明以及相对父修订版的变更。每个已编辑属性会同时显示旧值和新值，例如**画布宽度** 1920 → 1080。在侧边栏选择分支或检查点即可跳转。右键点击某行或打开 **⋮** 菜单可操作该修订版。**从此处比较**会将所选修订版设为对比起点，直到你停止比较。

使用箭头可展开或折叠编辑记录。即使所属分组已折叠，分叉点仍保持可见。继承的编辑在图表中仅在其原始分支上显示一次。

- **预览**会在独立的桌面窗口中打开只读副本。
- **切换到此版本**会打开任意修订版的可编辑副本。保存首次更改时会在该修订版处创建新分支；若未作编辑直接关闭，则不会创建新分支。
- 选中修订版可打开其所属分支、重命名分支或**设为默认**。更改默认分支仅影响后续打开操作，已在其他分支工作的编辑器不受影响。
- **创建检查点…**可为修订版添加标题和可选说明。检查点会将自上一个检查点以来的所有编辑（包括协作者的编辑）归为一组，后续编辑则在分支末端形成新分组。展开任意分组即可对单次编辑进行比较、检出或创建检查点。展开状态仅在本地视图生效。
- 检查点会显示在包含其修订版的每个分支上。例如，在线性历史中，在修订版 10 和 30 的检查点之间于修订版 20 添加检查点，会将分组拆分为 11–20 和 21–30；移除该检查点则会重新合并分组。所有修订版始终可用。

同一分支上的协作者各自保持独立的播放头和选区。Shrimply 会自动将兼容的编辑应用到最新修订版。若并发编辑发生冲突，**另存为新分支**会将你的草稿保存到单独分支并打开；**重新加载分支**会在用共享版本覆盖你的草稿前请求确认。实时编辑需要保持服务器连接。每个修订版最多只有一个父修订版，不支持跨分支合并。

- **另存为…**可将当前共享修订版保存为新的本地 `.shrimplydb` 项目或 `.shrimp` 快照。服务器历史记录保留在服务器上。请将同级 `.media` 文件夹与保存的文件一同保留。
- [Blender](../editor/integrations/blender.md) 和 [Manim](../editor/integrations/manim.md) 场景仅支持本地桌面项目——它们需要运行本地外部工具，并依赖未打包到服务器上的本地导入或外部资产。请先将其渲染为媒体文件，再添加到共享项目中。
- **设置 → 缓存 → 清除**会删除本地下载的媒体和固定的远程 Ebi 资产，不影响服务器存储。

### CLI 版本历史

请同步升级 Shrimply 和项目服务器。在 CLI 中使用 `SERVER_URL#PROJECT_UUID` 指定共享项目以跟随其当前默认分支。

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

将 `checkout` 或 `branches` 返回的 `target` 作为下一个 `--project` 参数以保持在该分支上。每次检出都会创建新的 target，重复使用同一 target 即可继续编辑。配合 `branches` 返回的分支 ID，可使用 `project history rename-branch --branch UUID --name NAME` 和 `project history make-default --branch UUID`。省略 `--grouped` 可列出每条编辑记录。

在 `restore` 中省略 `--dry-run` 可将恢复的修订版发布为新的分支头（如果期间有新编辑提交，`--expected-head` 会中止操作）。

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

容器会将 `/data/projects.sqlite` 与 `/data/projects.sqlite.blobs/` 存放在一起。若使用宿主机目录绑定挂载而非命名卷，请确保其对 UID/GID `10001` 可写（例如 `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`）并挂载到 `/data`。备份或迁移这两个路径前请先停止服务器。

升级到项目协议 7 时请同步升级编辑器和服务器。首次启动前请备份上述两个路径。升级会将现有修订版置于 **Main** 分支，保留其 ID，并将现有版本名称转为检查点。如需回滚，请将升级前的数据库和 blobs 一同恢复。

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
