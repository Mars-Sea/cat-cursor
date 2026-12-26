import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webDir = path.resolve(__dirname, '..');
const repoDir = path.resolve(webDir, '..');

// 1. Sync audio cues from assets/audio -> web/public/audio
const audioSrc = path.join(repoDir, 'assets', 'audio');
const audioDst = path.join(webDir, 'public', 'audio');
fs.mkdirSync(audioDst, { recursive: true });
for (const file of fs.readdirSync(audioSrc)) {
  if (file.endsWith('.wav')) {
    fs.copyFileSync(path.join(audioSrc, file), path.join(audioDst, file));
  }
}

// 2. Sync SKILL.md -> web/src/data/skillPrompt.ts and web/public/cat-cursor-pet-SKILL.md
const skillPath = path.join(repoDir, 'skills', 'cat-cursor-pet', 'SKILL.md');
const skillText = fs.readFileSync(skillPath, 'utf8');
fs.mkdirSync(path.join(webDir, 'src', 'data'), { recursive: true });
fs.writeFileSync(
  path.join(webDir, 'src', 'data', 'skillPrompt.ts'),
  `// Auto-synced from skills/cat-cursor-pet/SKILL.md\nexport const SKILL_PROMPT = ${JSON.stringify(skillText)};\n`,
  'utf8',
);
fs.writeFileSync(path.join(webDir, 'public', 'cat-cursor-pet-SKILL.md'), skillText, 'utf8');

// 3. Extract the example fox TOML from SKILL.md section 7 so visitors can try it too!
const foxMatch = skillText.match(/```toml\n(format = 1\nname = "小狐狸"[\s\S]*?)```/);
const foxToml = foxMatch ? foxMatch[1].trim() + '\n' : null;

// 4. Sync built-in & example pets -> web/src/data/seedPets.ts
const seedDefs = [
  {
    id: 'orange',
    file: path.join(repoDir, 'pets', 'orange', 'pet.toml'),
    builtin: true,
    featured: true,
    likes: 342,
    downloads: 1280,
    createdAt: '2026-12-01T10:00:00Z',
    descriptionZh: '经典暖橘虎斑猫，奶油色大眼睛，配有瓦楞纸箱专属窝与毛线球玩法。',
    descriptionEn: 'Classic orange tabby with cream eyes and a cozy cardboard box nest.',
  },
  {
    id: 'black',
    file: path.join(repoDir, 'pets', 'black', 'pet.toml'),
    builtin: true,
    featured: true,
    likes: 318,
    downloads: 1190,
    createdAt: '2026-12-01T09:00:00Z',
    descriptionZh: '丝绒黑猫与金色空心圆眼，夜空深蓝毛绒圆窝点缀星星徽章。',
    descriptionEn: 'Velvet black cat with hollow golden eyes and a midnight star cushion nest.',
  },
  {
    id: 'shiba',
    file: path.join(repoDir, 'examples', 'pets', 'shiba', 'pet.toml'),
    builtin: false,
    featured: true,
    likes: 264,
    downloads: 940,
    createdAt: '2026-12-10T10:00:00Z',
    descriptionZh: '元气卷尾柴犬，会坐立作揖、转圈欢呼、汪汪冒泡，配藤编骨头窝。',
    descriptionEn: 'Cheerful shiba with a curly tail who begs, spins, barks, and naps in a woven basket.',
  },
  {
    id: 'rabbit',
    file: path.join(repoDir, 'examples', 'pets', 'rabbit', 'pet.toml'),
    builtin: false,
    featured: true,
    likes: 229,
    downloads: 815,
    createdAt: '2026-12-11T10:00:00Z',
    descriptionZh: '双脚蹦跳步态的小白兔，长耳朵灵动摇摆，开心时会翻跟头，窝在花草垫里。',
    descriptionEn: 'Hopping white rabbit with long ears, joyful flips, and a blooming grass nest.',
  },
  {
    id: 'lihua-classic',
    file: path.join(repoDir, 'examples', 'pets', 'lihua-classic', 'pet.toml'),
    builtin: false,
    featured: true,
    likes: 196,
    downloads: 672,
    createdAt: '2026-12-14T10:00:00Z',
    descriptionZh: '中华田园经典棕狸花，橄榄绿猫眼配深背脊条纹，猎手般敏捷的伏击动作。',
    descriptionEn: 'Classic Chinese Li Hua brown tabby with olive-jade eyes and agile hunter moves.',
  },
  {
    id: 'lihua-socks',
    file: path.join(repoDir, 'examples', 'pets', 'lihua-socks', 'pet.toml'),
    builtin: false,
    featured: true,
    likes: 211,
    downloads: 734,
    createdAt: '2026-12-15T10:00:00Z',
    descriptionZh: '奶油白手套与开脸花纹的狸花猫，翡翠绿大眼，爱玩闹会主动扑爪。',
    descriptionEn: 'Tabby cat with white socks, cream bib, emerald eyes, and playful paws.',
  },
  {
    id: 'lihua-silver',
    file: path.join(repoDir, 'examples', 'pets', 'lihua-silver', 'pet.toml'),
    builtin: false,
    featured: false,
    likes: 174,
    downloads: 589,
    createdAt: '2026-12-16T10:00:00Z',
    descriptionZh: '冷调银灰狸花，炭黑鱼骨纹与琥珀金瞳，身段利落修长。',
    descriptionEn: 'Sleek silver-grey tabby with charcoal mackerel stripes and amber-gold eyes.',
  },
];

function parseSimpleMeta(tomlText, fallbackId) {
  const get = (key) => {
    const m = tomlText.match(new RegExp(`^${key}\\s*=\\s*"([^"]*)"`, 'm'));
    return m ? m[1] : '';
  };
  const nestStyle = (tomlText.match(/\[nest\][\s\S]*?style\s*=\s*"([^"]+)"/) || [])[1] || 'cushion';
  const gait = (tomlText.match(/\[habits\][\s\S]*?gait\s*=\s*"([^"]+)"/) || [])[1] || 'step';
  const actionsCount = (tomlText.match(/^\[\[actions\]\]/gm) || []).length;
  return {
    name: get('name') || fallbackId,
    author: get('author') === 'Cat Cursor' || !get('author') ? 'PawCursor' : get('author'),
    description: get('description'),
    voice: get('voice') || 'MEOW!',
    nestStyle,
    gait,
    actionsCount,
  };
}

const seedPets = seedDefs.map((def) => {
  const tomlText = fs.readFileSync(def.file, 'utf8');
  const meta = parseSimpleMeta(tomlText, def.id);
  return {
    id: def.id,
    slug: def.id,
    name: meta.name,
    author: meta.author,
    description: def.descriptionZh,
    descriptionEn: def.descriptionEn || meta.description,
    kind: 'rig',
    voice: meta.voice,
    nestStyle: meta.nestStyle,
    gait: meta.gait,
    actionsCount: meta.actionsCount,
    builtin: def.builtin,
    official: true,
    tomlText,
    likes: def.likes,
    downloads: def.downloads,
    createdAt: def.createdAt,
  };
});

if (foxToml) {
  const meta = parseSimpleMeta(foxToml, 'meadow-fox');
  seedPets.push({
    id: 'meadow-fox',
    slug: 'meadow-fox',
    name: meta.name,
    author: 'PawCursor',
    description: '在草丛边好奇寻踪的小狐狸，右键压低前身嗅探，站立时偶尔抬头嗅风。',
    descriptionEn: 'A curious meadow fox that sniffs on right-click and checks the wind while standing.',
    kind: 'rig',
    voice: meta.voice,
    nestStyle: meta.nestStyle,
    gait: meta.gait,
    actionsCount: meta.actionsCount,
    builtin: false,
    official: true,
    tomlText: foxToml.replace('author = "你的名字"', 'author = "PawCursor"'),
    likes: 185,
    downloads: 612,
    createdAt: '2026-12-18T10:00:00Z',
  });
}

const out = `// Auto-generated by web/scripts/sync-assets.mjs from pets/, examples/pets/, and skills/
import type { MarketplacePet } from '../types/pet';

export const SEED_PETS: MarketplacePet[] = ${JSON.stringify(seedPets, null, 2)};
`;

fs.writeFileSync(path.join(webDir, 'src', 'data', 'seedPets.ts'), out, 'utf8');
console.log(`Synced ${fs.readdirSync(audioDst).length} audio cues, SKILL.md, and ${seedPets.length} seed pets.`);
