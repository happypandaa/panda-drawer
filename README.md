# 熊猫小抽屉

**用 AI 做自己的软件。**

熊猫小抽屉是一款开源桌面软件。你可以直接用现成的小应用，让自己的 AI 把它改成你喜欢的样子，也可以和 AI 一起做一个全新的应用。没写过代码也能开始。

**[下载安装（macOS / Windows）](https://panda.zhimibuhui.com/download/)** · [官网](https://panda.zhimibuhui.com/) · [教程](https://panda.zhimibuhui.com/tutorials/) · [帮助](https://panda.zhimibuhui.com/wiki/) · [English](README.en.md)

![熊猫小抽屉的「我的应用」界面，右上角是「添加应用」按钮，下方列出拾闻、Readio、Radio Bob 和 Clack](https://panda.zhimibuhui.com/images/screens/s01-my-apps.webp)

## 你可以做什么

- **把 [Radio Bob](https://panda.zhimibuhui.com/apps/radio/) 改成复古收音机。** 试着告诉 AI「给它加个木质外壳，用旋钮调音量，换歌时让指针在刻度盘上滑动。」
- **用[拾闻](https://panda.zhimibuhui.com/apps/gleaner/)读简报。** 让自己的 AI 收集你关心的资讯，比如「我常用的开源软件这周有哪些新功能？」打开拾闻就能阅读和收藏。
- **[适配开源软件](https://panda.zhimibuhui.com/tutorials/port-open-source-app/)。** 把 GitHub 或 Gitee 上的小工具链接发给 AI，让它先评估是否适合，再改成能在小抽屉里打开的应用。
- **[从一个想法做起](https://panda.zhimibuhui.com/tutorials/create-your-app/)。** 比如「我想要一个便笺本，随手写下要买的东西，下次打开还能看到。」

## 三步上手

1. [下载安装熊猫小抽屉](https://panda.zhimibuhui.com/download/)，打开「我的应用」。
2. 点「添加应用」，从「推荐应用」里添加 Clack。打开它，选一篇短文练习打字。这一步不需要 AI。
3. 想改一处？从应用详情复制提示词，发给[自己的 AI 工具](https://panda.zhimibuhui.com/wiki/ai-workspace/)，再说「把练习时的正文放大一点」。改完重新加载 Clack，看看效果。

熊猫小抽屉不自带 AI。用 AI 修改或制作应用时，请自备能编辑本机文件的 AI 工具。AI 工具和部分应用使用的第三方服务可能收费。

## 系统要求

- **macOS 15 或更高版本**，需配备 Apple Silicon 芯片的 Mac。
- **Windows 10 22H2 或 Windows 11**，需 x64 处理器和 [WebView2 Evergreen](https://panda.zhimibuhui.com/wiki/webview2/)。

只添加来自可信来源的应用。应用的构建脚本和 Node.js 后台会在本机执行。

## 为熊猫小抽屉开发应用

一个 HTML 页面和一份 `panda.json` 就可以起步。需要本地数据库或附件时，可以使用网页 SDK。

[应用格式](docs/panda-project-format.md) · [AI 开发指南](skills/local-projects-app/SKILL.md) · [网页 SDK](packages/sdk/README.md) · [推荐应用](catalog/apps.json)

## 从源码运行熊猫小抽屉

开发需要 Node.js 22.12+（22.x）或 24.x、[仓库指定版本的 pnpm](package.json) 和 Rust。macOS 还需要 Xcode 工具链，Windows 需要 MSVC 和 Windows SDK。

```sh
git clone --branch develop https://github.com/happypandaa/panda-drawer.git
cd panda-drawer
pnpm install --frozen-lockfile
pnpm run dev
```

## 反馈与许可

欢迎在 [GitHub Issues](https://github.com/happypandaa/panda-drawer/issues) 报告问题或讨论改进。源码托管在 [GitHub](https://github.com/happypandaa/panda-drawer) 和 [Gitee](https://gitee.com/mycolorfuldays/panda-drawer)。

项目采用 [Apache-2.0](LICENSE) 许可证，第三方代码与资源遵循各自的许可。
