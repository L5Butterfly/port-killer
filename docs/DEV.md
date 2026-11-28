# 本地调试与打包

端口终结者是 Tauri 2 桌面应用：前端 Vue，后端 Rust。端口列表、杀进程都走桌面进程里的系统 API，**必须在原生窗口里运行**，不能只用浏览器打开 `localhost:1420`。

## 环境要求

| 工具 | 说明 |
| --- | --- |
| Node.js 18+（建议 22） | 前端与 `@tauri-apps/cli` |
| Rust stable | [rustup](https://rustup.rs/) |
| Windows：MSVC | Visual Studio Build Tools，勾选「使用 C++ 的桌面开发」 |
| Windows：WebView2 | Win10 一般已自带 |
| Linux：WebKitGTK 4.1 等 | 见下文 `scripts/build-linux.sh` |

PowerShell 若执行 `npm` 报 `UnauthorizedAccess`，改用 `npm.cmd`。

## 安装

在仓库根目录：

```bash
npm install
```

首次还会由 `tauri` 拉取 Rust 依赖，需要能访问 crates.io。

## 本地启动调试

在仓库根目录执行：

```bash
npm run tauri:dev
```

等价于 `npx tauri dev`。它会：

1. 启动 Vite（`http://localhost:1420`）
2. 编译 Rust 调试版
3. **弹出标题为「端口终结者」的桌面窗口**

请只在这个桌面窗口里操作。改 Vue 会热更新；改 `src-tauri` 里的 Rust 会自动重编并重启窗口。

### 不要这样做

```bash
npm run dev
```

这条只起前端。用 Chrome 打开 `http://localhost:1420` 时没有 Tauri 桥，页面会提示无法读取本机端口（以前是 `Cannot read properties of undefined (reading 'invoke')`）。

调试时若浏览器被自动打开，关掉即可，回到桌面窗口。

### 调试建议

- 列表默认只显示 **LISTEN**。搜纯数字按精确端口 / PID，`3306` 不会匹配 `33060`。
- 查看 **mysqld / redis** 等服务的启动命令：在窗口右上角点 **管理员运行**（弹出 UAC），不必先开管理员 CMD。详情弹窗可 **复制详情** 到剪贴板。
- 只编 Rust、不启窗口：`cd src-tauri && cargo check`。

## 打包 Windows

必须在 **Windows** 本机执行（不能交叉编 WebView2 安装包）。推荐 NSIS 安装包，比 MSI/WiX 少踩下载失败。

```powershell
cd d:\Agent\port-killer
npm.cmd install
npx tauri build --bundles nsis
```

也可：

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1
```

产物：

| 文件 | 路径 |
| --- | --- |
| 免安装可执行文件 | `src-tauri\target\release\port-killer.exe` |
| NSIS 安装包 | `src-tauri\target\release\bundle\nsis\*.exe` |
| 拷贝汇总（脚本会复制） | `release\` |

`tauri.conf.json` 里 `bundle.targets` 为 `all` 时，不带 `--bundles` 可能还会尝试 MSI。国内环境 WiX 工具下载常失败，请显式 `--bundles nsis`。

若提示找不到 NSIS：安装 [NSIS 3](https://nsis.sourceforge.io/)，并把安装目录加入环境变量 `NSIS_PATH`（例如 `C:\Program Files (x86)\NSIS`）后重试。

## 打包 Linux

Linux 包依赖 WebKitGTK，**不能从 Windows 交叉编译**，必须在 Linux 或 WSL 里构建。

### 方式一：WSL Ubuntu（本机已装 WSL 时）

```powershell
wsl -d Ubuntu
```

在 WSL 里（仓库若在 `D:\Agent\port-killer`）：

```bash
cd /mnt/d/Agent/port-killer
bash scripts/build-linux.sh
```

脚本会安装 `libwebkit2gtk-4.1-dev` 等依赖，然后打 **AppImage** 和 **deb**。WSL 里还需要已安装 Node.js、npm、Rust（`curl https://sh.rustup.rs -sSf | sh`）。

产物：

| 文件 | 路径 |
| --- | --- |
| AppImage | `src-tauri/target/release/bundle/appimage/*.AppImage` |
| deb | `src-tauri/target/release/bundle/deb/*.deb` |
| 拷贝汇总 | `release/` |

### 方式二：原生 Linux

```bash
bash scripts/build-linux.sh
```

### 方式三：GitHub Actions

仓库工作流：`.github/workflows/linux-build.yml`（名称「Linux 打包」）。

- 打 `v*` 标签会自动跑
- 也可在 Actions 里手动 **workflow_dispatch**

下载产物 artifact：`linux-bundles`。

## 命令对照

| 目的 | 命令 |
| --- | --- |
| 桌面调试 | `npm run tauri:dev` |
| 仅前端（不能测端口） | `npm run dev` |
| Windows 安装包 | `npx tauri build --bundles nsis` |
| Linux AppImage + deb | `bash scripts/build-linux.sh` |

版本号改两处并保持一致：`src-tauri/tauri.conf.json` 的 `version`，以及 `package.json` 的 `version`。
