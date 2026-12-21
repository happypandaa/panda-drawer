# Panda Drawer

**Build your own apps with AI.**

Panda Drawer is an open-source desktop app. Use small apps as they are, ask your own AI to customize them, or turn an idea into a new app. You can start even if you’ve never written code.

**[Download and install for macOS or Windows](https://panda.zhimibuhui.com/en/download/)** · [Website](https://panda.zhimibuhui.com/en/) · [Tutorials](https://panda.zhimibuhui.com/en/tutorials/) · [Help](https://panda.zhimibuhui.com/en/wiki/) · [中文](README.md)

![Panda Drawer’s My apps screen with the Add application button above Gleaner (拾闻), Readio, Radio Bob, and Clack](https://panda.zhimibuhui.com/images/screens/s01-my-apps-en.webp)

## What you can do

- **Give [Radio Bob](https://panda.zhimibuhui.com/en/apps/radio/) a vintage radio look.** Try asking your AI, “Give it a wooden case and a volume knob. Make the needle slide across the dial when the song changes.”
- **Read a personal briefing in [Gleaner](https://panda.zhimibuhui.com/en/apps/gleaner/).** Ask your own AI to gather news on a topic you follow, like what’s new this week in the open-source tools you use. Open Gleaner to read the stories and save your favorites.
- **[Adapt an open-source tool](https://panda.zhimibuhui.com/en/tutorials/port-open-source-app/).** Send your AI a GitHub or Gitee link. Ask it to check whether the tool is a good fit, then adapt it to run in Panda Drawer.
- **[Start with an idea](https://panda.zhimibuhui.com/en/tutorials/create-your-app/).** Try “Make me a notes app where I can jot down things to buy and see my list the next time I open it.”

## Get started in three steps

1. [Download and install Panda Drawer](https://panda.zhimibuhui.com/en/download/), then open **My apps**.
2. Click **Add application** and add Clack from **Recommended apps**. Open it and pick a short passage to practice typing. No AI needed.
3. Want to change something? Copy the prompt from Clack’s app details, send it to [your AI tool](https://panda.zhimibuhui.com/en/wiki/ai-workspace/), then ask it to make the practice text larger. Reload Clack to try the change.

Panda Drawer doesn’t include an AI tool. To customize or build apps with AI, bring your own tool that can edit files on your computer. AI tools and third-party services used by some apps may charge fees.

## System requirements

- **Mac** with Apple Silicon and macOS 15 or later.
- **Windows 10 22H2 or Windows 11** on x64 with [WebView2 Evergreen](https://panda.zhimibuhui.com/en/wiki/webview2/).

Only add apps from sources you trust. App build scripts and Node.js backends run on your computer.

## Build an app for Panda Drawer

Start with an HTML page and a `panda.json` manifest. Use the web SDK when your app needs a local database or attachments.

[App format](docs/panda-project-format.md) · [Building apps with AI](skills/local-projects-app/SKILL.md) · [Web SDK](packages/sdk/README.md) · [App catalog](catalog/apps.json)

## Run Panda Drawer from source

You need Node.js 22.12 or later in the 22.x series, or 24.x, the [pinned pnpm version](package.json), and Rust. macOS also needs the Xcode toolchain. Windows needs MSVC and the Windows SDK.

```sh
git clone --branch develop https://github.com/happypandaa/panda-drawer.git
cd panda-drawer
pnpm install --frozen-lockfile
pnpm run dev
```

## Feedback and license

Report bugs or discuss improvements in [GitHub Issues](https://github.com/happypandaa/panda-drawer/issues). The source is available on [GitHub](https://github.com/happypandaa/panda-drawer) and [Gitee](https://gitee.com/mycolorfuldays/panda-drawer).

Panda Drawer uses the [Apache-2.0 license](LICENSE). Third-party code and assets retain their own licenses.
