---
name: cat-cursor-pet
description: 为桌面宠物程序 Cat Cursor 制作或修改宠物，包括外形、花纹、习惯、姿势和自定义动作，并检查、预览、安装。当用户想要新的光标宠物、想让宠物学会新动作、想改 pet.toml、或想把 Codex 宠物精灵图装进 Cat Cursor 时使用。Use when the user wants to create, edit, animate, preview or install a pet for Cat Cursor.
---

# 给 Cat Cursor 做宠物

Cat Cursor 让一只宠物代替鼠标箭头：它追着指针跑，点击时伸爪，久不动会坐下、趴下、睡着。每只宠物是一个文件夹，里面只有数据，没有代码。你的任务是把用户的描述变成这样一个文件夹，亲眼看过预览，再装进程序。

程序位置：不确定。macOS 一般在 `/Applications/Cat Cursor.app/Contents/MacOS/cat-cursor`，Windows 是用户放 `cat-cursor.exe` 的地方；找不到就问用户。

下文用 `cat-cursor` 代表这个程序。路径里有空格时记得加引号。

## 一、先选做法

| | 骨骼包 | 精灵图包 |
|---|---|---|
| 文件 | `pet.toml` | `pet.json` 和一张透明底的精灵图 |
| 适合 | 四足动物：猫、狗、兔子、狐狸、熊、老虎、小恐龙、独角兽 | 任何角色：人、机器人、鸟、已有的画 |
| 动作 | 自己写关键帧，想要什么动作都行 | 固定 9 种状态，每种一行图 |
| 你需要会 | 只写文字 | 生成图片 |

用户要的是四足动物，或者强调「自定义动作」，用骨骼包。用户要的是特定人物、两足角色，或者已经有 Codex 宠物，用精灵图包。拿不准时，说清两者的差别再问用户。

## 二、流程

1. **弄清要什么。** 用户说得够清楚就直接做。不够时最多问三个问题：是什么动物、什么颜色和特征、想要哪些动作（点击、抚摸、闲着时各做什么）。其余自己拿主意，做完再让用户改。
2. **建工作文件夹。** 文件夹名就是宠物的 id，用小写英文和连字符，例如 `red-panda`。`black` 和 `orange` 已被内置宠物占用。
3. **先写外形**，跑一次预览，像了再写动作。
4. **检查：** `cat-cursor --check 文件夹`。写错的字段名、颜色格式或 TOML 语法会直接指出位置；其余取值问题会一次列全，全部改完再查。
5. **预览：** `cat-cursor --preview 文件夹 out.png`，然后**打开图片看**。每个动作再单独看一次：`cat-cursor --preview 文件夹 out.png left_click`。同一触发有几个动作时，用它在文件里的序号，从 1 数起。
6. **改到满意。** 对照第八节的清单，通常要改 3 到 6 轮。不要没看预览就交付。
7. **安装：** `cat-cursor --install 文件夹`。程序开着时一秒内就会认出来。再装一次就是更新。
8. **告诉用户：** 在托盘图标的「宠物」菜单里选它；有哪些动作，各怎么触发；想改哪里可以直接说。

**不能运行命令时**，把完整的 `pet.toml` 发给用户，并说明：托盘图标 → 宠物 → 打开宠物文件夹，在里面新建一个以 id 命名的文件夹，把文件存成 `pet.toml`（UTF-8）。菜单里出现名字就能选；显示「格式有误」时，让用户运行 `--check` 并把结果贴回来。

## 三、坐标和单位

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

顶层字段：`name`（菜单里显示，最多 24 个字，可用中文）、`author`、`description`、`voice`（调音量时喊的话）。

**对话泡只能写 A 到 Z、`!`、`?`、`~`、`.` 和空格，最多 8 个字符。** 中文写不出来，用 `"WOOF!"`、`"MEOW~"`、`"NYA!"` 这类。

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
sit_after = 6          # 鼠标不动多少秒后坐下
lie_after = 13         # 必须大于 sit_after
sleep_after = 40       # 必须大于 lie_after
gait = "step"          # step 走和跑，hop 像兔子那样跳
```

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

在内置姿势上加一点偏移，让站姿、坐姿有自己的性格。能改的姿势：`stand`、`sit`、`lie`、`sleep`、`stretch`（按住拖动时伸懒腰）、`ball`（滚轮时团成球）、`fallen`（被晃晕后仰躺）。通道见下一节，但 `turn`、`flip`、`roll`、`mouth`、`reach_left`、`reach_right` 只能用在动作里。

```toml
[poses.stand]
tail_lift = 40         # 柴犬那样翘着卷起来的尾巴
tail_curl_up = 110

[poses.sleep]
ear_back = 45
```

## 六、骨骼包：自定义动作 `[[actions]]`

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

| `on` | 什么时候 | 不写时它会 |
|---|---|---|
| `left_click` | 按左键 | 伸左爪拍指针 |
| `right_click` | 按右键 | 伸右爪拍指针 |
| `middle_click` | 按中键 | 两只爪子一起拍 |
| `shake` | 轻轻摇晃鼠标，相当于抚摸 | 转一圈，打呼噜，冒爱心 |
| `hard_shake` | 用力摇晃鼠标 | 转晕摔倒 |
| `volume` | 调音量 | 喊 `voice` |
| `standing` | 站着时，隔一阵一次 | 没有 |
| `sitting` | 坐着时，隔一阵一次 | 侧身伸懒腰 |
| `lying` | 趴着时，隔一阵一次 | 没有 |
| `sleeping` | 睡着时，隔一阵一次 | 没有 |
| `walk` | 走路时，每走一步循环一次 | 没有 |
| `run` | 奔跑时，每跑一步循环一次 | 没有 |

- `standing`、`sitting`、`lying`、`sleeping` 可以加 `every = [最短, 最长]`，单位是秒。站着默认 `[1.5, 4]`，其余默认 `[12, 30]`。宠物默认 6 秒就坐下，所以 `standing` 的间隔不要长。
- `walk`、`run` 只能有 `tracks`，不能有 `seconds`、`say`、`effect`。
- 同一个触发写几个动作时，每次随机挑一个，这样更活泼。总共最多 24 个动作。
- 滚轮（团成球打滚）、按住拖动（伸懒腰）、等待加载（坐下，额头转圈）和回猫窝是内置的，只能用 `[poses]` 微调。

### 通道

所有值都**加在当前姿势上**，0 就是不变。括号里是单向的最大值。

| 通道 | 正方向 |
|---|---|
| `turn` (1080) | 整个身子转圈，正数是从上往下看的顺时针 |
| `flip` (1080) | 翻跟头，正数往前，负数是后空翻 |
| `roll` (1080) | 侧滚，正数往它的右边 |
| `jump` (45) | 整个身子和四只脚离地，影子会变小 |
| `squash` (0.25) | 正数拉长，负数压扁 |
| `mouth` (0 到 1) | 张嘴 |
| `reach_left`、`reach_right` (0 到 1) | 前爪伸向指针，1 是碰到。用了它，宠物会先转过去面对指针 |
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

- 每个通道 2 到 24 个关键帧，时刻从正好 0 升到正好 1。
- 首尾的值必须是 0，这样动作前后接得上。`turn`、`flip`、`roll` 的结尾也可以是整圈，如 360、-360、720。
- `walk`、`run` 的首尾只要相等，不必是 0。
- 关键帧之间自动平滑。写成 `[0.4, 5, "hit"]` 表示猛地砸到这个值，`burst` 就在第一个 `"hit"` 时迸开。

### 让动作好看

1. **预备。** 起跳前先下蹲：`jump` 到 -2，`squash` 到 -0.15，占前 15% 到 20%。
2. **落地要压。** 着地那一刻 `squash` 到 -0.15，再弹回 0。
3. **先后有别。** 耳朵、尾巴、头比身子晚 0.05 到 0.1 才动。
4. **幅度给够。** 屏幕上宠物只有约 80 个点高。位移小于 3、角度小于 8 度基本看不出来。
5. **时长。** 点击 0.4 到 0.9 秒，太长会跟不上连点；抚摸 1 到 2.5 秒；闲着时的小动作 1.2 到 4 秒。
6. **抬前爪时重心后移。** 坐着抬起两只前爪，`chest_y`、`head_y` 也要跟着抬。

常用做法：
- 后空翻：`flip` 从 0.18 的 0 到 0.78 的 -360，`jump` 在中间到 34 左右，首尾加 `squash`。翻跟头时 `jump` 至少 25，不然头会擦地。
- 摇尾巴：`tail_side` 在 30 和 -30 之间来回 3 到 4 次，`hips_x` 跟着晃 1.5。
- 洗脸：坐着，两只前爪 `y` 到 34、`z` 到 13 交替起落，`head_pitch` 18，`eye_open` -0.9。
- 歪头：`head_roll` 14，停一会儿，再到 -14。
- 叫：`mouth` 开合两次，`head_pitch` 每次到 -18，配 `say`。
- 打滚：`roll` 到 360，`jump` 到 6 左右，`seconds` 1.2 以上。

## 七、完整的例子

一只会后空翻、会摇尾巴的小狐狸。

```toml
format = 1
name = "小狐狸"
author = "你的名字"
description = "An orange fox with dark socks and a big bushy tail."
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

# 左键：扑一下
[[actions]]
on = "left_click"
seconds = 0.7
effect = "burst"

[actions.tracks]
reach_left = [[0, 0], [0.2, 0], [0.45, 1, "hit"], [0.7, 0.8], [1, 0]]
reach_right = [[0, 0], [0.2, 0], [0.45, 1, "hit"], [0.7, 0.8], [1, 0]]
hips_y = [[0, 0], [0.2, -5], [0.45, 7], [1, 0]]
squash = [[0, 0], [0.2, -0.12], [0.45, 0.08], [0.7, -0.05], [1, 0]]
ear_back = [[0, 0], [0.2, 25], [0.5, -10], [1, 0]]

# 抚摸：后空翻，冒爱心
[[actions]]
on = "shake"
seconds = 1.1
effect = "hearts"

[actions.tracks]
squash = [[0, 0], [0.15, -0.2], [0.3, 0.12], [0.75, 0.05], [0.85, -0.18], [1, 0]]
jump = [[0, 0], [0.15, -1], [0.48, 34], [0.8, 0, "hit"], [1, 0]]
flip = [[0, 0], [0.18, 0], [0.78, -360], [1, -360]]
eye_happy = [[0, 0], [0.1, 1], [0.9, 1], [1, 0]]

# 站着：摇尾巴
[[actions]]
on = "standing"
seconds = 1.4
every = [1.5, 4]

[actions.tracks]
tail_side = [[0, 0], [0.15, 32], [0.32, -32], [0.5, 32], [0.68, -32], [0.85, 20], [1, 0]]
hips_x = [[0, 0], [0.15, 1.5], [0.32, -1.5], [0.5, 1.5], [0.68, -1.5], [0.85, 1], [1, 0]]

# 坐着：左右歪头，好奇地看你
[[actions]]
on = "sitting"
seconds = 2.4
every = [5, 14]

[actions.tracks]
head_roll = [[0, 0], [0.15, 16], [0.42, 16], [0.55, -16], [0.85, -16], [1, 0]]
ear_out_left = [[0, 0], [0.2, 0], [0.3, 20], [0.4, 0], [1, 0]]
ear_out_right = [[0, 0], [0.6, 0], [0.7, 20], [0.8, 0], [1, 0]]
```

## 八、看预览时检查什么

总览图第一行是四个角度的大图，然后是走、跑、每种休息和反应，最后每个自定义动作一行。

- 正面能一眼认出是什么动物吗？轮廓（耳朵、口鼻、尾巴）比花纹重要。
- 眼睛有没有被口鼻部挡住？`mouth` 张开时看得见吗？看不见就加大 `mouth.forward`。
- 侧面和背面有没有悬空、穿出来的部件？
- 睡觉、团成球、摔倒时，帽子和角有没有戳出奇怪的形状？
- 毛色和背景分得开吗？宠物外面有一圈近白色的描边（`#F6F6F3`），所以白色动物的毛用 `#EFE3DA` 这类稍深的颜色，不要用纯白。深色动物的 `line` 要比毛色亮一点。
- 动作的每一格都不同吗？几乎一样就是幅度太小。
- 输出里有 `warning: … cut off` 时，那一格超出了窗口，减小 `jump` 或缩小部件。

缩小到实际大小（约 80 像素高）再看一眼。细节太多会糊成一团，去掉一些。

## 九、精灵图包

和 Codex 的自定义宠物是同一种格式，`~/.codex/pets/` 里的文件夹可以直接安装：`cat-cursor --install ~/.codex/pets/名字`。

`pet.json`：

```json
{
  "id": "robot",
  "displayName": "小机器人",
  "description": "A tiny round robot.",
  "spritesheetPath": "spritesheet.webp",
  "voice": "BEEP!",
  "scale": 1.0
}
```

`voice` 和 `scale`（0.5 到 1.4）是 Cat Cursor 多认的两项，可以不写。图片和 `pet.json` 放在同一个文件夹。

精灵图：PNG 或 WebP，透明底，宽 1536、高 1872，分成 8 列 9 行，每格 192 × 208。没用到的格子保持全透明。

| 行 | 状态 | 帧数 | 在 Cat Cursor 里什么时候出现 |
|---|---|---|---|
| 0 | `idle` | 6 | 站着 |
| 1 | `running-right` | 8 | 往右追指针 |
| 2 | `running-left` | 8 | 往左追指针 |
| 3 | `waving` | 4 | 左键、右键、调音量 |
| 4 | `jumping` | 5 | 中键、轻轻摇晃 |
| 5 | `failed` | 8 | 用力摇晃 |
| 6 | `waiting` | 6 | 久不动：坐下、趴下、睡觉 |
| 7 | `running` | 6 | 滚轮 |
| 8 | `review` | 6 | 等待加载 |

高 2288 的版本多两行，是朝 16 个方向看的姿势：从正上方开始顺时针，每格 22.5 度，第 9 行 8 个，第 10 行 8 个。没有这两行也完全可以。

做法：
1. 如果你有制作 Codex 宠物的技能（如 `hatch-pet`），用它做图，再用本技能安装。
2. 否则先生成一张角色定稿，再**逐行**生成，每行都附上定稿作参考，要求同一角色、同一比例、纯色底、帧与帧之间留空。
3. 用脚本抠掉底色，把每帧等比缩放后放进 192 × 208 的格子：脚底对齐到同一条线，水平居中，四周至少留 6 像素。
4. 一次生成整张图通常对不齐，不要那样做。
5. `--check` 会指出哪些格子是空的，`--preview` 能看到它在各种状态下的样子。

你不能生成图片时，直接告诉用户，并建议改做骨骼包。
