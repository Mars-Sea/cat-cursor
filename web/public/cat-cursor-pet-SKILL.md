---
name: cat-cursor-pet
description: 为 PawCursor（Cat Cursor）制作或修改动物、人物和其他桌面角色。根据角色性格设计外形、动作、习惯和专属窝，检查、预览并按需安装骨骼包或精灵图包。仅在用户手动显式调用本技能时触发。Manual invocation only.
disable-model-invocation: true
---

# 给 PawCursor 做宠物

PawCursor 让桌面角色跟随指针，回应点击、摇晃、停留等事件。每个角色是一个只含数据的文件夹。**先想清楚它是谁，再决定它怎么回应。** 触发名规定何时播放，角色的身体、经历和性格决定画面里发生什么。

程序位置：不确定。macOS 一般在 `/Applications/PawCursor.app/Contents/MacOS/cat-cursor`（旧版为 `Cat Cursor.app`），Windows 是用户放 `PawCursor-windows-*.exe` 的地方，Linux `.deb` 安装后在 `/usr/bin/pawcursor`（或用户放 `.AppImage` 的地方）；找不到就问用户。

下文用 `cat-cursor` 代表这个程序，用「文件夹」代指实际角色目录。路径里有空格时记得加引号。

## 一、先想象这个角色在桌面上生活

从用户的描述、参考图或已有宠物包里找线索。修改已有角色时，先看原来的动作和习惯，保留用户想留下的特点。信息足够就直接做，只有会改变方向的偏好不清楚时才问。无需让用户逐个指定按键动作。

把性格落到可见的行为上。比如同样收到右键点击，警觉的兔子可能先转一只耳朵，头跟过去，定住片刻；贪睡的兔子却把耳朵往后一搭，眯起眼睛继续打盹。想想它平时把重心放在哪儿，受到打扰时哪里最先动，放松后又保留什么小习惯。也可以从人物的职业、随身道具、机器的工作方式或虚构生物的运动规律出发。

挑最能传达身份的时刻来设计。让移动、回应、独处和休息看起来属于同一个角色，允许安静、迟疑、突然爆发或有意的反差。合适的默认行为可以保留，不设动作数量或触发覆盖目标。遵守字段范围和播放约定，示例中的动作和节奏可自由替换。

### 按表现需求选格式

| | 骨骼包 | 精灵图包 |
|---|---|---|
| 文件 | `pet.toml` | `pet.json` 和一张透明底的精灵图 |
| 适合 | 能借用四足骨架、希望多角度转身或分别回应不同按键的角色 | 需要自由轮廓、双足表演、道具动作、形变或沿用已有画风的角色 |
| 可设计 | 在已有姿势、步态和关节上叠加关键帧，按事件选动作 | 沿用标准图集，或用 v2 为各事件指定帧、节奏和定位点 |
| 边界 | 附件可独立运动，主体仍为四足骨架 | 标准图集有共用行，独立动画需要支持 v2 的 Cat Cursor |

两种格式都能表达个性。比如机械犬可以用骨骼做利落的步态，也可以用精灵图画出外壳展开。优先满足用户最在意的表现。遇到格式冲突，说明具体取舍，给出可实现的做法。骨骼包看第三至七节和第十节，精灵图包看第九节。两者都可按第十一节设计反馈，按第八节验收。

## 二、流程

1. **建工作副本。** 文件夹名就是 id，推荐 `red-panda` 这类名字。长度 1 到 40 个字符，不能以点开头、首尾有空白或含控制字符。`black` 和 `orange` 已被占用。每个文件夹只放一种包，配置用 UTF-8，最大 256 KiB。
2. **试做。** 先试最能说明角色的轮廓和动作，再补足其余状态。对能靠观察判断的选择，保持外形、触发和视角一致，试不同的动作或节奏，比较后再定。沿用现成表演时也检查它是否符合这个角色。
3. **校验。** 运行 `cat-cursor --check 文件夹`，按报错修正。通过只代表数据可加载。查看 warning，特别是闲置动作的等待范围。用 `cat-cursor --simulate 文件夹 idle` 检查真实调度时间线，也可选 `rapid-click`、`drag`、`sleep-cycle`、`nest`，或用 `interactions` 检查右键、中键、长按、滚轮、加载、音量、急转和摇晃。最长模拟 180 秒。它模拟输入，不安装、不移动系统指针。
4. **预览。** 运行 `cat-cursor --preview 文件夹 out.png` 并打开图片。看窝用 `cat-cursor --preview 文件夹 nest.png nest`。第七节的狐狸可用 `cat-cursor --preview 文件夹 click.png right_click` 查看分镜。触发名只选第一项，同名的非步态动作按整个文件中 `[[actions]]` 的序号单独看，从 1 开始，如 `cat-cursor --preview 文件夹 variant.png 2`。没有自定义 `volume` 时，末尾传 `volume` 可看内置音量反馈。
5. **验收与交付。** 按第八节检查，修正后复查。需要安装时用 `cat-cursor --install 文件夹`，同 id 会更新已有包。告诉用户如何从托盘的「宠物」菜单选用、如何触发特色行为，以及实际验证了什么。

**无法运行程序时**，交付已完成的包，说明未验证项。手动安装可从托盘「宠物 → 打开宠物文件夹」放入整个角色文件夹。精灵图包需要同时提供 JSON 和图片。

## 三、骨骼包的坐标和单位

- `x` 朝宠物自己的左边，`y` 朝上，`z` 朝它的前方。它面对屏幕外时，它的左边在画面右侧。
- 距离的单位：站着的猫从脚到耳尖约 80，头宽约 42。角度一律用度。
- 颜色写成 `"#EE8E35"`。
- 站立时的位置，设计动作时拿来参考：

| 部位 | x | y | z |
|---|---|---|---|
| 胯 | 0 | 28 | -16.5 |
| 胸 | 0 | 29.5 | 14 |
| 头 | 0 | 53 | 23 |
| 前爪 | ±10 | 0 | 17 |
| 后爪 | ±10 | 0 | -17 |

坐着时胯高 14.5、胸高 33.5、头高 61.5，前爪在 z 14；趴着时胯高 14、胸高 15、头高 30。

## 四、骨骼包：外形

`pet.toml` 必须有 `format = 1`、`name` 和 `[colors]` 里的 `fur`、`line`、`eye`、`lid`。其余都可省略，省略就是内置猫的样子。写错的字段名会报错，不会被忽略。

顶层字段：`name`（菜单里显示，最多 24 个字，可用中文）、`author`、`description`、`voice`（调音量时的气泡文字，默认 `MEOW!`，非猫角色记得检查）。

**`voice` 和 `say` 转成大写后只能含 A 到 Z、`!`、`?`、`~`、`.` 和空格，最多 8 个字符。** 例如 `"OH!"`、`"BEEP!"` 或 `"..."`。它们控制气泡文字，音效另用第十一节的配置。

```toml
[colors]
fur = "#DE8F43"        # 必填。全身的底色
line = "#8A4B1C"       # 必填。部位交叠处的线，用比毛色深的同色系
eye = "#FFF3D6"        # 必填。眼睛
lid = "#4A2512"        # 必填。闭眼时的弧线
pupil = "#0F0806"      # 瞳孔。不写的话眼睛是空心圆环
mouth = "#7A1F2B"      # 张开的嘴
stripe = "#B65718"     # 写了就有整套虎斑条纹
ear_inner = "#F3B9BE"  # 耳朵内侧
head = "#DE8F43"       # 以下都是分部位换色，不写就跟 fur 一样
ears = "#5A3A22"
body = "#DE8F43"
front_legs = "#DE8F43"
back_legs = "#DE8F43"
paws = "#FBEEDC"       # 袜子
tail = "#DE8F43"
tail_tip = "#FBEEDC"

[shape]                # 相对内置猫的倍数
head_width = 1.0       # 0.7 到 1.35
head_height = 1.0      # 0.7 到 1.35
head_depth = 1.0       # 0.7 到 1.35
hips = 1.0             # 0.7 到 1.35
belly = 1.0            # 0.7 到 1.35
chest = 1.0            # 0.7 到 1.35
leg_length = 1.0       # 0.6 到 1.25
leg_width = 1.0        # 0.6 到 1.6

[ears]
shape = "pointed"      # pointed 尖、round 圆、floppy 垂、long 长、none 没有
length = 1.0           # 0.3 到 2.0
width = 1.0            # 0.5 到 1.8

[tail]
length = 1.0           # 0.05 到 1.5
radius = [4.6, 3.5, 1.9]  # 根部、中间、尖端，各 1 到 10

[eyes]
size = 1.0             # 0.4 到 1.6
spread = 1.0           # 0.5 到 1.8，越大越靠两侧
up = 0                 # -20 到 30，往上移多少度

[mouth]                # 嘴张开的位置。有口鼻部时要往前移，否则被盖住
size = 1.0             # 0.3 到 1.6
forward = 0            # -5 到 20
up = 0                 # -10 到 10

[habits]
sit_after = 6          # 静止多久开始坐下，1 到 3600 秒
lie_after = 13         # 必须大于 sit_after
sleep_after = 40       # 必须大于 lie_after，最多 7200 秒
gait = "step"          # step 走和跑，hop 像兔子那样跳
```

### 运动与微动作（可选）

这些值是默认值。按角色需要挑选，先比较它静止、转身和急停时的样子。比如机械角色可关闭呼吸、摆动、耳朵抽动和眨眼。关闭视线跟随也可以保留姿势自带的眼神。

```toml
[motion]
inertia = 1.0       # 加减速时倾斜，0 到 2
bounce = 1.0        # 点击压缩和转身轻跳，0 到 2
turn_speed = 1.0    # 转向、关节响应、步频各 0.5 到 1.5
reaction_speed = 1.0
stride_rate = 1.0
follow_distance = 36 # 地面单位，24 到 64

[idle]
breathing = 1.0     # 呼吸幅度、抽耳、摆尾和身体摆动各 0 到 2
ear_twitch = 1.0
tail_sway = 1.0
sway = 1.0
breath_rate = 1.0   # 0.5 到 1.5
blinking = true
stretch = true       # 允许坐着时自动伸懒腰，有 sitting 动作时自动让位
blink_interval = [1.8, 4.5] # 秒，0.3 到 300
look_at_cursor = true
```

### 专属窝 `[nest]`

每只宠物都可以绑定自己独特的回窝休息样式（不写时默认是经典燕麦色毛绒圆窝）。挑一个和角色气质相配的窝，会让宠物更有个性：

```toml
[nest]
style = "cushion"      # 样式，见下表
outer = "#EFE3D0"      # 外圈/主体色，可省略（按样式默认）
inner = "#89A89B"      # 内垫/内部填充色，可省略
accent = "#B6865C"     # 点缀色：铭牌、花朵、编织纹、胶带、光环等，可省略
badge = "paw"          # 前沿小徽章，可省略（按样式默认）
scale = 1.0            # 大小倍数，0.8 到 1.15，默认 1.0
```

- `style` 可选：`cushion`（毛绒圆窝，适合猫狗和大部分宠物）、`box`（瓦楞纸箱配小毯子，适合猫和仓鼠）、`basket`（藤编圆篮，适合柴犬、小熊等田园感宠物）、`grass`（花草窝，适合兔子、狐狸、森林动物）、`cloud`（蓬松云朵窝，适合独角兽、小羊、梦幻角色）、`pad`（发光科技底座，适合机器人、外星人、科幻角色）。
- `badge` 可选：`paw`（爪印）、`star`（星星）、`heart`（爱心）、`flower`（小花）、`bone`（骨头）、`bolt`（闪电）、`none`（无徽章）。
- 配色建议：`inner` 要和宠物毛色拉开明暗或色相差距，这样宠物蜷在窝里睡觉时才不会被内垫吃掉轮廓。

### 加上去的立体部件 `[[parts]]`

口鼻部、鼻子、角、帽子、鬃毛、翅膀都用它拼。每个部件是一颗球，或者从 `from` 到 `to` 的一根圆头棍，两端粗细可以不同。

```toml
[[parts]]
on = "head"            # head、chest、hips、tail
from = [0, -6.5, 11]   # x, y, z，各 -45 到 45
to = [0, -6.2, 17]     # 不写就是一颗球
radius = 7.2           # 0.4 到 16
radius_to = 5.2        # 另一端的半径，不写就一样粗
color = "#FBEEDC"      # 不写就跟所在部位同色
mirror = false         # true 时在另一侧再来一个
```

原点和方向：
- `head`：头的中心。头是半径约 20.8 × 16 × 17.2 的椭球（再乘 `shape`），所以鼻子在 z 17 以外，头顶在 y 16 以上，脸颊在 x 20 左右。
- `chest`、`hips`：肩和胯的中心，z 朝头，y 朝背，半径约 14.5。背上的东西 y 要大于 14。
- `tail`：尾巴尖，z 继续朝外。

上限：镜像的算两个，总共 24 个；`parts` 里最多 5 种不同颜色。

### 画上去的花纹 `[[marks]]`

不改变轮廓，只是颜色：腮红、眉点、白肚皮、奶牛斑、背上的条纹。

```toml
[[marks]]
on = "head"
shape = "oval"
at = [44, -18]         # 头上：从脸正中往它的左边转多少度，再往上多少度
size = [3.4, 2.2]      # 两个半径，0.3 到 20
color = "#F6A9B1"
opacity = 0.6          # 0 到 1，不写是 1
mirror = true

[[marks]]
on = "body"
shape = "stripe"
at = [0.5, 10]         # 身上：0 是胯，1 是胸，两端可以到 -0.5 和 1.5；
to = [0.5, 80]         # 后一个是从脊背往它的左边转多少度，180 是肚皮
width = 1.8            # 中间最宽处的一半，0.3 到 8
color = "#4A2512"
mirror = true
```

头上的参考位置：眼睛约在 `[28, 7]`，嘴约在 `[0, -20]`，额头 `[0, 40]`，脸颊 `[46, -20]`。白肚皮用 `at = [0.5, 180]`，白胸口用 `at = [1.35, 180]`。上限 32 个，镜像的算两个。

## 五、骨骼包：习惯姿势 `[poses]`

在内置姿势上加一点偏移，让站姿、坐姿有自己的性格。能改的姿势：`stand`、`sit`、`lie`、`sleep`、`stretch`（坐着时内置的伸懒腰，定义 sitting 后不再自动触发）、`ball`（滚轮时团成球）、`fallen`（被晃晕后仰躺）。通道见下一节，但 `turn`、`flip`、`roll`、`mouth`、`reach_left`、`reach_right` 只能用在动作里。

```toml
[poses.stand]
tail_lift = 40         # 柴犬那样翘着卷起来的尾巴
tail_curl_up = 110

[poses.sleep]
ear_back = 45
```

## 六、骨骼包：自定义动作 `[[actions]]`

先看省略时的实际表现，再决定要覆盖哪些事件。下例展示如何写轨道、气泡和特效，可独立取舍。所有动作合计最多 64 个，每个动作至少要有轨道、气泡文字或特效中的一项。

```toml
[[actions]]
on = "left_click"      # 什么时候做，见下表
seconds = 0.9          # 时长，0.2 到 10
say = "WOOF!"          # 可省略
effect = "burst"       # 可省略。hearts 爱心，stars 星星，burst 指针处迸开的线

[actions.tracks]       # 每个通道一行关键帧 [时刻, 值]，时刻从 0 到 1
jump = [[0, 0], [0.25, -2], [0.5, 18], [0.75, 0, "hit"], [1, 0]]
ear_back = [[0, 0], [0.5, 40], [1, 0]]
```

### 触发

| `on` | 什么时候 | 未定义时的默认行为（供核对） |
|---|---|---|
| `left_click` | 按左键 | 伸左爪拍指针 |
| `right_click` | 按右键 | 伸右爪拍指针 |
| `middle_click` | 按中键 | 两只爪子一起拍 |
| `shake` | 轻轻摇晃鼠标，相当于抚摸 | 转一圈，打呼噜，冒爱心 |
| `hard_shake` | 用力摇晃鼠标 | 转晕摔倒 |
| `volume` | 调音量 | 显示 `voice` 气泡 |
| `standing` | 站着时，隔一阵一次 | 没有 |
| `sitting` | 坐着时，隔一阵一次 | 侧身伸懒腰 |
| `lying` | 趴着时，隔一阵一次 | 没有 |
| `sleeping` | 睡着时，隔一阵一次 | 没有 |
| `walk` | 走路时随步态循环 | 基础步态 |
| `run` | 奔跑时随步态循环 | 基础步态 |

- **事件和闲置动作**需要 `seconds`（0.2 到 10 秒）。同一触发默认从候选中随机选一项。要连贯表演可用下文的 `then`。自定义点击会占用播放时间，连点可能排队，关键反馈尽量让人尽早看见。
- **闲置时机。** 只有 `standing`、`sitting`、`lying`、`sleeping` 可写 `every = [最短, 最长]`（秒），最短在 0.5 到 3600 之间，最长不小于最短。站立默认 `[1.5, 4]`，其余默认 `[12, 30]`。进入稳定姿势后才开始等，切换姿势可能打断。默认第 6 秒坐下、第 13 秒趴下，若想看见坐姿小动作，需缩短间隔或延长坐姿。单独预览能播放不代表日常能等到。
- **步态叠加。** `walk`、`run` 使用 `on` 加 `tracks` 或附件轨道。同类轨道会一起生效，走跑交替时按速度混合。即使按序号预览，也要看叠加后的幅度。可用姿势通道及 `mouth`，不能用 `turn`、`flip`、`roll`、`reach_left`、`reach_right`。
### 事件与默认表现

其他 `on` 值按输入和状态触发。一次输入可产生多个事件。

- 左键 `double_click`、`multi_click`（相邻 0.35 秒内的第二次、第三次及以后）、`long_press`（0.5 秒）、`release`。首击不延迟。
- `drag_start`、`drag`、`drag_end`，滚轮 `scroll_up`、`scroll_down`、`scroll_end`。
- `move_start`、`move_stop`、`sharp_turn`、`sudden_stop`。
- `sit_down`、`lie_down`、`fall_asleep`、`wake`，以及 `nest_start`、`nest_arrive`、`in_nest`、`nest_leave`。
- `loading_start`、`loading`、`loading_end`，音量 `volume_up`、`volume_down`、`mute`、`unmute` 优先于 `volume`。方向未知时使用通用事件。

用 `[responses]` 配置事件，如 `scroll_up = "disable"`。省略时有动作就替换，否则继承。显式 `inherit` 只用内置表现，`replace` 使用自定义动作，`overlay` 同时保留内置表现，`disable` 不播放该项。姿势转换、指针跟随和回窝本身仍会执行。持续交互用 `drag`、`loading`、`in_nest` 循环。闲置和走跑不使用 responses。

### 变体、打断与分段（非步态动作可选）

在 `[[actions]]` 内、轨道表之前填写。先筛选条件和冷却，再取最高 `priority`（默认 0）的候选，按 `weight`（0.001 到 10000，默认 1）抽取。`avoid_repeat = true` 在同优先级还有选择时避开上一次。`cooldown` 从开始播放计秒（0 到 3600）。替换模式下没有候选时不回退猫动作。

```toml
[[actions]]
on = "right_click"
id = "peek"
seconds = 0.7
hold = [0.25, 0.65]
priority = 2
when = { recent_count_min = 3, within = 5 }
cooldown = 2
interruptible = true
[actions.tracks]
head_roll = [[0, 0], [0.5, 18], [1, 0]]
```

`when` 可加 `posture`（stand、sit、lie、sleep、moving、nest）。次数条件按同一事件最近 1 到 16 次计算，含本次，配 `within`（0.01 到 300 秒），不用于闲置。可另写低优先级的日常反应。`hold` 在指定的进度区间保持轨道中点，起止严格位于 0 和 1 之间。用 `then = "另一个唯一id"` 串联同一触发的后续动作，不能成环，后续段不参与随机抽取。

`interruptible` 控制后续点击是否可抢占主动作，或同事件能否重启叠加动作。拖动、重摇、回窝等状态切换优先。不同事件的局部动作可以并行，避免同时大幅修改相同关节。

### 通道

关节值是相对当前姿势的偏移，0 表示不改变。整身旋转、张嘴和伸向指针由专用通道控制。括号内单个数值表示正负上限，同类四肢的范围相同。

| 通道 | 正方向 |
|---|---|
| `turn` (1080) | 整个身子转圈，正数是从上往下看的顺时针 |
| `flip` (1080) | 翻跟头，正数往前，负数是后空翻 |
| `roll` (1080) | 侧滚，正数往它的右边 |
| `jump` (45) | 整个身子和四只脚离地，影子会变小 |
| `squash` (0.25) | 正数拉长，负数压扁 |
| `mouth` (0 到 1) | 张嘴 |
| `reach_left`、`reach_right` (0 到 1) | 前爪向指针伸展的程度，1 为最大。使用时会转向指针 |
| `hips_x`、`hips_y`、`hips_z` (25) | 胯：往左、往上、往前 |
| `chest_x`、`chest_y`、`chest_z` (25) | 胸：同上 |
| `head_x`、`head_y`、`head_z` (25) | 头：同上 |
| `hips_roll`、`chest_roll`、`head_roll` (60) | 往它的右边歪 |
| `head_yaw` (120) | 头往左转 |
| `head_pitch` (60) | 低头，负数是抬头 |
| `ear_back`、`ear_back_left`、`ear_back_right` (100) | 耳朵往后倒 |
| `ear_out`、`ear_out_left`、`ear_out_right` (100) | 耳朵往两侧倒 |
| `front_left_x`、`front_left_y`、`front_left_z` (40、60、40) | 左前爪：往左、往上、往前 |
| `front_right_x`、`front_right_y`、`front_right_z` | 右前爪 |
| `back_left_x`、`back_left_y`、`back_left_z` | 左后爪 |
| `back_right_x`、`back_right_y`、`back_right_z` | 右后爪 |
| `tail_lift` (120) | 尾巴根往上抬。站立时本来是 50 |
| `tail_curl_up` (270) | 尾巴越往尖端越往上卷。站立时本来是 55 |
| `tail_side` (120)、`tail_curl_side` (180) | 尾巴往左摆、往左卷。竖过垂直线的部分左右会反过来 |
| `tail_wave` (1) | 尾巴起伏的幅度，平时是 0.05 |
| `look_x`、`look_y` (1) | 眼珠往左、往上 |
| `eye_open` (1) | 平时是 1，`-0.9` 是眯上，`0.15` 是睁大 |
| `eye_happy` (1) | 到 `1` 时变成笑眼 |

### 关键帧的规矩

- 每个通道 2 到 24 个关键帧，时刻从 0 严格递增到 1。时刻不同可以取相同值来保持姿势。
- 非步态动作首尾的值必须是 0，这样动作前后接得上。`turn`、`flip`、`roll` 的结尾也可以是整圈，如 360、-360、720。
- `walk`、`run` 的首尾只要相等，不必是 0。
- 关键帧之间自动平滑。写成 `[0.4, 5, "hit"]` 表示猛地砸到这个值，`burst` 在各通道最早的 `"hit"` 时迸开，未标注时在进度 0.4 触发。

### 让动作读得出来（创作建议）

- 先找观众在小尺寸下看得见的部位。后脚被身体遮住时，可以让重心和耳尖传达那一下震动。若用户指定了跺脚，就保留跺脚，换角度或加强身体反应。
- 用时间表达态度。同样的转头，耳朵抢先、头突然跟上再停住，显得警觉；先眯眼，慢慢转到一半又收回，显得不情愿。把同一动作换个节奏试播，观察性格是否改变。
- 根据材质和重量选择预备、缓冲和跟随。松软的身体可以落地回弹，金属关节可以干脆停住，漂浮角色可以持续滑行。用接触点、支撑和轮廓判断可信度。无需统一下蹲幅度、滞后比例或时长。

## 七、完整例子：一只在草丛边寻踪的狐狸

这只狐狸追踪气味。右键时压低前身探鼻，尾巴随之扬起。闲站时偶尔抬头嗅风。左键等交互沿用默认行为。示例展示怎样把一个习惯贯穿不同场景，具体动作可随角色重写。

```toml
format = 1
name = "小狐狸"
author = "你的名字"
description = "一只对陌生气味格外好奇的小狐狸。"
voice = "YIP!"

[colors]
fur = "#E0702A"
line = "#8A3A10"
eye = "#2A150C"
pupil = "#0C0604"
lid = "#4A1F0C"
ear_inner = "#3A2018"
paws = "#3A2018"
tail_tip = "#FBF0E2"

[shape]
head_width = 0.96
head_height = 0.94
belly = 0.94
leg_length = 1.05
leg_width = 0.9

[ears]
shape = "pointed"
length = 1.05
width = 1.1

[tail]
length = 1.05
radius = [4.0, 8.0, 3.4]

[eyes]
size = 0.78
spread = 1.02

[mouth]
forward = 8.5
up = -1.5

[nest]
style = "grass"
outer = "#6D9B58"
inner = "#B7CE7E"
accent = "#E0702A"
badge = "star"

[poses.stand]
tail_lift = -35
tail_curl_up = -5

# 尖尖的口鼻部和鼻头
[[parts]]
on = "head"
from = [0, -5.5, 10]
to = [0, -5.8, 20]
radius = 7.0
radius_to = 3.6
color = "#FBF0E2"

[[parts]]
on = "head"
from = [0, -3.6, 23]
radius = 2.0
color = "#241410"

# 白脸颊、白胸口
[[marks]]
on = "head"
shape = "oval"
at = [44, -22]
size = [9, 6]
color = "#FBF0E2"
mirror = true

[[marks]]
on = "body"
shape = "oval"
at = [1.35, 180]
size = [12, 11]
color = "#FBF0E2"

# 贴近地面嗅两下，尾巴扬起保持平衡
[[actions]]
on = "right_click"
seconds = 0.68

[actions.tracks]
chest_y = [[0, 0], [0.24, -10], [0.69, -10], [1, 0]]
head_y = [[0, 0], [0.25, -21], [0.42, -16], [0.57, -21], [0.69, -21], [1, 0]]
head_z = [[0, 0], [0.25, 12], [0.69, 12], [1, 0]]
head_pitch = [[0, 0], [0.25, 26], [0.42, 14], [0.57, 26], [0.69, 26], [1, 0]]
tail_lift = [[0, 0], [0.32, 36], [0.70, 36], [1, 0]]
ear_back = [[0, 0], [0.28, 25], [0.72, 25], [1, 0]]

# 偶尔迎风抬鼻，保持片刻
[[actions]]
on = "standing"
seconds = 1.1
every = [2, 4]

[actions.tracks]
head_pitch = [[0, 0], [0.24, -22], [0.63, -22], [1, 0]]
head_y = [[0, 0], [0.24, 6], [0.63, 6], [1, 0]]
ear_out_right = [[0, 0], [0.32, 0], [0.48, 25], [1, 0]]
```

## 八、看预览时检查什么

- **看角色。** 缩到实际显示尺寸（默认约 80 点高）。先不看名字，在副本里尽量排除辅助气泡和特效的影响，能从轮廓、重心、动作顺序和停顿读出什么？如果拿掉文字就失去个性，试着强化角色特有的身体反应。文字本身就是表演时，保留它并检查可读性。
- **看节奏。** 总览是抽样图，骨骼动作特写也只采样 15 格。能播放时，按实际时序连续看起势、停顿、回位和循环接缝，试连点、移动中点击、停下到休息。允许相同画面持续多帧，检查有意停住时观众是否已看见反馈。只看了分镜就说明尚未验证实时手感。
- **看默认行为。** 对照角色设定检查移动、点击、轻摇、重摇、滚轮、拖动、音量、加载、闲置和回窝。留意非猫角色继承的拍爪、转圈或猫叫气泡。能调整的按需调整，无法单独覆盖的如实说明。精灵图还要看共用行在各个场景是否都说得通。
- **看造型。** 骨骼包检查正侧背面、闭眼张口、蜷缩和摔倒时的遮挡、穿插、悬空。口鼻挡住嘴时可调 `mouth.forward`。检查近白描边与毛色的对比。精灵图检查轮廓、比例、落点和跨帧抖动。出现 `cut off` 时定位出界帧，调整部件、动作轨迹或缩放。
- **看休息。** 比较 `nest` 和 `in nest`，检查轮廓、内垫对比、大小与休息姿态。待机和睡眠也可以有辨识度，留出安静的时间。

## 九、精灵图包

### 根据角色选择图集

若多个事件适合同一段回应，可以直接用标准图集。若左键要敬礼、右键要翻书，或角色需要不同的待机和睡眠姿势，使用本节末尾的 v2 扩展。以下共用行说明针对标准图集。

行名用于定位和播放。比如 `waving` 对应一次短回应，巡检机器人可以扫过一道光，腼腆的邮差可以把信封举到脸前再放下。它们都能回应点击和音量变化。若把这一行画成「音量变大」，右键时也会出现同一含义。先找共用事件都适合的表演，再画关键帧。

左右移动可以滑行、飞行或小跑，注意方向和相位衔接。`waiting` 兼顾休息和睡眠，可以设计成慢慢暗下来的呼吸灯。眼神、手势、道具和留白都能表达性格。想让角色静止时可以重复画面，所有使用中的格子仍要有内容。

### 文件与播放约定

已有的 Codex 宠物可以先用 `--check` 检查兼容性。兼容的包可直接用 `cat-cursor --install ~/.codex/pets/名字` 安装。

`pet.json`：

```json
{
  "id": "robot",
  "displayName": "小机器人",
  "description": "一台用扫描光回应指令的巡检机器人。",
  "spritesheetPath": "spritesheet.png",
  "voice": "BEEP!",
  "scale": 1.0,
  "nest": {
    "style": "pad",
    "outer": "#586273",
    "inner": "#38404E",
    "accent": "#4ED0E5",
    "badge": "bolt"
  }
}
```

Cat Cursor 要求 `displayName`（1 到 24 个字符）和 `spritesheetPath`（同目录文件名）。实际 id 取文件夹名。`voice`（默认 `HEY!`，字符限制同第四节）、`scale`（0.5 到 1.4）和 `nest`（字段同第四节的 `[nest]`）可选。精灵图包不读取骨骼包的动作轨道。

精灵图：PNG 或 WebP，最大 32 MiB，透明底，宽 1536、高 1872，分成 8 列 9 行，每格 192 × 208。每个使用中的格子都要有可见像素（至少一个像素的 alpha 大于 24）。建议未用格留透明。

| 行 | 状态 | 每帧基础时长（毫秒，按播放顺序） | 出现时机 |
|---|---|---|---|
| 0 | `idle` | 6 帧，280、110、110、140、140、320 | 空闲 |
| 1 | `running-right` | 8 帧，120 × 7、220 | 向右追指针 |
| 2 | `running-left` | 8 帧，120 × 7、220 | 向左追指针 |
| 3 | `waving` | 4 帧，140 × 3、280 | 左键、右键、调音量 |
| 4 | `jumping` | 5 帧，140 × 4、280 | 中键、轻摇 |
| 5 | `failed` | 8 帧，140 × 7、240 | 重摇 |
| 6 | `waiting` | 6 帧，150 × 5、260 | 坐、趴、睡 |
| 7 | `running` | 6 帧，120 × 5、220 | 滚轮 |
| 8 | `review` | 6 帧，150 × 5、280 | 等待加载 |

移动行会随速度变速，睡眠时非移动行以 0.4 倍速播放。切换左右方向时延续进度。快速移动或晃晕可能盖过点击反馈，连续触发同一行也未必从头播放。把关键变化放在容易看见的位置，利用较长的末帧停留或回位。

可选的 1536 × 2288 版本多两行注视姿势，从正上方开始顺时针每格 22.5 度，第 9、10 行各 8 格，选用时要填满 16 格。没有这两行时注视会回到 `idle`。

### 制作与检查

- 可以复用素材、逐行绘制或生成。用同一份造型参考和统一比例，保留角色有意的形变。没有制图能力时说明缺少的素材，给出分镜；仅在四足骨架能满足需求时提议换格式。
- 以待机行的可见范围确定基准高度和地面，整套图保持同一坐标系。落地帧稳住支撑点，腾空或漂浮时保留高度差。避免逐帧裁紧、独立缩放或强行贴底，以免抖动或抹掉起跳。
- 用 `--check` 找空帧，用总览、`nest` 和 `volume` 看合成效果。精灵图行名不能用作 `--preview` 的动作参数。另按表中时长播放各行，检查循环和共用场景，尤其注意状态切换时会不会跳位。

### 可选扩展图集 v2（Cat Cursor 专用）

旧包保持原样。需要独立回应时，在 JSON 顶层增加 `catCursor`。以下示例保留旧 9 行，再加一行，左键鞠躬，右键举信。右键使用第 9 行后四格。旧版带朝向时用 `baseRows: 11` 并把新图移到第 11 行以后。也可以用 `baseRows: 0` 从零设计，此时必须映射 idle，未指定时回到 idle。

```json
{
  "displayName": "小邮差",
  "spritesheetPath": "mail.png",
  "catCursor": {
    "version": 2, "baseRows": 9,
    "habits": {"sit_after": 8, "lie_after": 20, "sleep_after": 50},
    "animations": {
      "bow": {"row": 9, "frames": 4, "durations": [90, 120, 320, 160]},
      "letter": {"row": 9, "column": 4, "frames": 4, "fps": 8}
    },
    "events": {"left_click": "bow", "right_click": "letter"}
  }
}
```

- 单图 1 到 32 行，仍为 8 列，最多 128 个片段。行列从 0 开始，按行连续读取，可跨行。引用的格子必须可见。基础行仍按旧规则检查。用 `cat-cursor --preview 文件夹 clip.png clip:bow` 检查完整片段。
- `durations` 为每帧 16 到 10000 毫秒，或指定 `fps`（1 到 60，默认 10）。`playback` 可选 `once`、`loop`、`hold`、`ping_pong`。短事件通常用 once，循环和保持用于持续状态。片段可设整数 `priority`，高优先级先播。同事件可绑定名称数组，依次轮换。
- 可映射第六节事件以及 `idle`、`move_left`、`move_right`，例如用 `sleeping` 单独画睡姿。状态片段可被单次动作打断。支持 `habits` 和 `motion` 的移动相关参数。全局或片段 `anchor` 为格内像素 [x,y]，指定角色相对地面的定位点。用 `propAnchor` 标记道具的握点，按全局定位点换算，拖动时让手对准此处。单次事件使用循环或保持时，下一次移动、休息等状态变化会结束该片段。

## 十、可动附件和表情（骨骼包）

`[habits]` 的 gait 还可选 `float`（站立和移动时离地起伏）或 `glide`（滑行，无自动迈步），都可叠加 walk/run 轨道。用 `eye_open_left`、`eye_open_right` 各自调整左右眼开合，范围 -1 到 1。

```toml
[[parts]]
id = "wing"
on = "chest"
from = [10, 8, 0]
to = [32, 20, -8]
radius = 5
mirror = true
color = "#6496E0"

[[actions]]
on = "left_click"
seconds = 0.6
[actions.tracks]
eye_open_left = [[0, 0], [0.45, -1], [1, 0]]
[actions.parts.wing]
rotate_z = [[0, 0], [0.3, 55], [0.7, -15], [1, 0]]
```

附件 id 唯一，新增挂点 front_left、front_right、back_left、back_right、ear_left、ear_right。方向以本地坐标为准，以 from 为轴心，变换后再镜像。可改 x、y、z（±45），rotate_x、rotate_y、rotate_z（±1080 度），scale（相对 1 的增量，-1 到 2，-1 隐藏）。附件关键帧同普通轨道，非步态首尾回零。需要淡出或变色时在部件上加 `foreground = true`，会渲染成前景贴片，始终盖在身体上。此时可用 opacity（-1 到 0 的增量），配 `tint_to = "#FFB960"` 可用 tint（0 到 1）过渡到目标色。需要真实遮挡的实体附件用 scale 收起。

## 十一、角色反馈（两种包均可选）

先挑角色需要的回应。例如邮差拖动时拿信封，到窝时冒出几片叶子，机械角色可以关闭爱心和呼噜线，改用信号灯。道具和声音仍服从用户的托盘开关。精灵图 v2 把以下字段按相同层次写进 JSON 的 `catCursor.feedback`。

```toml
[feedback]
prop = "letter"
accent = "#48A6CD"
hearts = false
purr = false
trail = true

[feedback.effects]
left_click = "spark"
nest_arrive = "leaves"

[feedback.sounds]
meow = "brush"
purr = "off"

[feedback.event_sounds]
right_click = "pat"
```

- 拖动道具 `prop` 可选 yarn（默认毛线球）、bone、letter、book、orb、off。开启托盘里的「拖动时玩毛线球」才会显示。道具共用抛出与回弹动作。
- `hearts`、`purr`（呼噜线）、`stars`、`impact`、`sleep`（睡眠符号）、`bubble`、`volume_badge` 分别控制视觉反馈，默认开启。`trail` 为移动拖尾，默认关闭。`accent` 指定新特效和道具的强调色。
- `effects` 将事件映射到短特效，同时触发时只显示最后触发的一项。也可在单个骨骼动作上写 `effect`，可选 hearts、stars、burst、spark、ripple、notes、leaves。持续拖动、加载和窝内休息只在进入时触发事件反馈。
- `sounds` 重新指定内置声音，`event_sounds` 在事件发生时优先选音。声音可选 meow、mew、pat、brush、fall、purr、sleep、off。要取消稍后落爪的声音，用 `sounds` 里的 `pat = "off"`。整只宠物静音用 `[feedback]` 下的 `silent = true`。只支持内置采样，预览与模拟不会发声。
