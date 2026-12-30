# Fluent GPUI 控件验收

## WinUI 3 和 Toolkit 新增控件

[浅色滑块动效对照](RangeMotion-Light.webp) 和 [深色滑块动效对照](RangeMotion-Dark.webp) 同时展示 Toolkit 原生模板与 GPUI 控件。每次状态改变后，在 0 到 256 毫秒之间按 16 毫秒间隔取样。两侧以四分之一速度播放，同一块区域放大 8 倍。原生端在模板上切换视觉状态并定位故事板，GPUI 端按相同时间推进动画时钟。原生端的强调色来自系统，GPUI 使用库内色板。

在仓库根目录运行以下命令，重新生成浅色和深色各 28 组并排对照、16 段 Gallery 回放以及校验清单。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/toolkit-parity/extra.ps1
```

结果在 `target/Fluent-Review` 和 `target/Fluent-Review.zip`。对照动图在 `light`、`dark`，交互录制在 `replay`、`replay-dark`。测试只向隐藏的 Gallery 测试窗口派发事件。每次回放都检查操作结果。画面顶部标明事件或帧号，圆圈标出指针坐标。动画预览取自 `light/RangeMotion.webp` 和 `dark/RangeMotion.webp`。

除 RangeMotion 外，原生对照是属性变化后的稳定画面。颜色选择器使用 640 × 520 DIP，其余使用 640 × 360 DIP。帧级差异按前景并集计算，排除与背景各通道相差不超过 4 的像素。回放是应用内实际输入序列，采用受控时钟。SwapChainPanel 使用 BGRA 帧与 GPUI 纹理，尚未实现 DXGI 交换链和独立输入源。Reveal 使用局部指针高光。MonochromaticOverlayPresenter 和系统材质只有 GPUI 回放，原生合成层不在位图捕获范围内。

## 早期 Toolkit 21 个控件

范围为 `f6388be2..82579ff` 引入的 21 个 Community Toolkit 控件。参照版本为 `vendor/community-toolkit-windows` 的 `141e405ebd79545e9a8436c87a1069a01db355b1`。旧实现为 `82579ffcb97509bd9f21f4aa121cd1b83f7820c4`，新版为本次构建的工作区。

## 查看

[浅色连续对照](Toolkit-Light.webp) 和 [深色连续对照](Toolkit-Dark.webp) 按 P0、P1、P2 的顺序播放所有控件，左侧原生 WinUI，右侧 Fluent GPUI。每一侧保持原始分辨率。

解压整个 `Toolkit-Review.zip` 后用 Edge 或 Chrome 打开 `index.html`。`index.html` 已内嵌全部动图和逐帧数据，可以单独复制到其他电脑离线运行。右上角的“差异一览”可定位每个控件色差最大的帧。也可以直接查看 `controls.md` 里的 WebP 链接和接口示例。空格暂停或继续，左右键逐帧，原始尺寸适合找 1 像素级差异。浅色和深色共享该控件的验收结论。浏览器按本批 WebP 的指纹保存备注，请用右上角导出 JSON 留档。首次打开时所有项目均为待验收。

| 目录 | 每个控件的内容 |
| --- | --- |
| `compare/{light,dark}` | 左侧为原生 WinUI，右侧为本次 GPUI，两侧同尺寸 |
| `changes/{light,dark}` | 左侧为修改前，右侧为本次 GPUI |
| `native`、`before`、`gpui` | 三套独立的无标题栏原始分辨率动图 |
| `replay` | 在 Gallery 实际派发点击、拖动或按键，记录操作后的渲染结果。每个控件一段 |

## 怎样看差异

对照帧的容器是 640 × 360 DIP。WinUI 从 `RenderTargetBitmap` 取像素，GPUI 从独立窗口的 DirectX 渲染结果取像素。两端读取 `cases.tsv`、`inputs.json` 并在相同参数下分别绘制。两套 GPUI 测试容器都在布局时遵循 XAML 的像素取整规则，奇数像素的居中余量向前侧取整。Gallery 在 Windows 下使用灰度抗锯齿，组件库不修改宿主的全局文字渲染策略。配对前检查实际尺寸、背景、前景和内容变化。普通对照是稳定状态序列，禁用 GPUI 过渡，不证明两套系统动画曲线或帧率完全相同。旧版缺失的接口采用它能提供的最接近配置，调用适配见 `baseline.py`。

操作回放使用浅色 Gallery、受控的动画时钟和实际窗口事件。只截取测试窗口内容区。录制后加入顶部事件名和鼠标位置圆圈。事件、停留时间和坐标见 `events.tsv`，负坐标表示该帧没有鼠标标注。时间由测试脚本控制，不用于推断端到端输入延迟。CameraPreview 使用同源测试图，原版使用预览占位图，新版使用 BGRA 帧。两边均未调用摄像头。ImageCropper 使用 Toolkit 随附的 Owl.jpg。LayoutTransformControl 提供文字、底色和 SVG 变换，不能自动变换任意 GPUI 控件子树。

`measurements.csv` 的 `step` 从 0 开始，播放器帧号从 1 开始。前景为两边任一 RGB 通道与背景差超过 4 的像素并集。空白背景不参与平均。改造前后的比较额外使用三套前景的并集，将两个实现和原版放在同一区域内比较。文字在不同栅格化方式、字距、字形和布局取整下可能有明显差异。GPUI 图标使用随库附带的 Fluent System Icons，WinUI 示例使用原生符号。主题色也会受系统调色板影响。

| 字段 | 含义 |
| --- | --- |
| `active_pixels` | 参与对比的前景像素数 |
| `mean_abs_rgb` | 前景 RGB 各通道绝对差的均值，0 到 255 |
| `over_32_pct` | 前景中任一通道绝对差大于 32 的像素百分比 |
| `max_edge_delta_px`、`max_edge_delta_dip` | 整体前景外接矩形四条边最大偏差，不能反映内部元素的每一处偏差 |
| `three_way_pixels`、`before_rgb_same_area`、`current_rgb_same_area` | 三套前景的并集大小，以及这片区域内两个实现各自相对原版的平均通道差 |
| `identical` | 原始整帧 RGB 逐像素相同才为 1 |

`validation.json` 记录版本、尺寸、帧数、时长和 SHA-256。打包程序会重新解码每一个 WebP，逐帧比较源画面与解码画面的 RGB 和累计停留时长。编码器可将连续相同的画面合并。无损核验只说明动图忠实保留各自来源，控件与原版的视觉差异仍由验收人判断。

## 在仓库中重现

需要 Windows x64、可用的交互桌面及 DirectX、仓库 Rust 工具链、.NET 10 SDK、Windows App SDK 1.8 运行时，以及 Python 3.10 以上的 Pillow 和 NumPy。首次构建需要 NuGet 和 Cargo 依赖。在仓库根目录运行以下命令。

```powershell
git submodule update --init --recursive vendor/community-toolkit-windows
python -m pip install pillow numpy
powershell -NoProfile -ExecutionPolicy Bypass -File tools/toolkit-parity/capture.ps1
```

捕获使用主显示器的缩放，建议使用 150%。新结果写入 `target/Toolkit-Review` 和 `target/Toolkit-Review.zip`。缓存、中间帧和旧版临时源码在 `target/toolkit-parity`。脚本只从历史提交导出旧版本，不切换当前分支。

单独运行 `python tools/toolkit-parity/measure.py` 检查前景与外框。默认的 4 DIP 限值只用于发现裁切等较大回归。使用 `--strict` 时任何不同像素都会导致失败。单独运行 `python tools/toolkit-parity/pack.py` 从现有源帧重新编码并生成验收包。加 `--publish-previews` 会同时刷新本目录的两条连续对照动图。

## Standards

1. 摄像头切换按钮和裁剪手柄需要阻挡下层命中，已在覆盖层处理。
2. 树与选择条需要在鼠标操作时清除键盘焦点标志，已分别处理按下及抬起。
3. 标签替换可能在被拒绝前损失选区，现先完成许可检查，并检查回调重入。
4. 富文本导入的令牌编号可能冲突，现校验文档并延续唯一编号。
5. 裁剪图像缓存可能误用已释放的源标识，现核对图像所有权。
6. 验收程序原先假定固定像素尺寸，现读取实际渲染尺寸并核验编码结果。
7. 输入框换行计算应与实际布局共用测量结果，已移除重复的固定宽度估算。
8. 文本框自动增高独立于外观颜色，现使用显式高度限制。
9. 示例数据应尽量保持一致，三套实现共用输入向量，宿主代码独立。
10. 三个尺寸控件保留各自的构建入口，外观、方向与步长实现已共享。

## Spec

1. 标签输入需覆盖总数上限、选择、删除、拒绝替换和事件顺序，已补充模型及测试。
2. 富文本建议需校验当前查询、维护提及范围、选中整词、清理历史及恢复令牌，已补充文档模型和编辑操作。
3. 分隔条需读取真实网格约束并区分拖动、按键步长，已接入 Grid 测量结果。
4. 等分与瀑布流布局需要正确处理固定项越界、间距和换列临界点，已修正布局计算。
5. 裁剪比例与最小选区需围绕正确的中心和锚点计算，已加入约束、手柄和导出检查。
6. 仪表盘需同时处理外部输入和指针输入的角度与步长，统一使用值域中的取整规则。
7. 容易把属性序列误认成真实操作。尺寸、透明度、裁剪比例分别取样，操作回放单独提供。未验证原生与新版在连续输入下的逐毫秒一致性。

Standards 共 10 项，首要问题为覆盖层点击穿透。Spec 共 7 项，首要问题为编辑选择与令牌数据的一致性。
