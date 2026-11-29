# 端口终结者

本机端口占用查看与进程结束。技术栈：Tauri 2 + Vue 3 + Rust。支持 **Windows** 与 **Linux**。

技术栈、环境安装、调试与打包总览见 **[技术栈文档.md](技术栈文档.md)**。逐步命令也可对照 **[docs/DEV.md](docs/DEV.md)**。

## 快速开始（调试）

```bash
npm install
npm run tauri:dev
```

会弹出标题为「端口终结者」的**桌面窗口**。不要用浏览器打开 `http://localhost:1420`：那里没有系统权限，读不到端口。

## 打包（摘要）

Windows（本机）：

```powershell
npx tauri build --bundles nsis
```

或 `powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1`。

Linux 必须在 Linux / WSL 上构建（依赖 WebKitGTK，不能从 Windows 交叉编译）：

```bash
bash scripts/build-linux.sh
```

也可在 GitHub Actions 跑工作流「Linux 打包」。

产物目录：`src-tauri/target/release/bundle/`，脚本还会拷一份到 `release/`。
