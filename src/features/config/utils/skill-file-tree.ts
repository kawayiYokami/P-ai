import type { SkillFileItem } from "../../../types/app";

export type SkillFileTreeRow =
  | {
    kind: "dir";
    /** 目录的相对路径，展开状态按它记 */
    key: string;
    name: string;
    depth: number;
    /** 该目录下（含子层）的文件总数：折叠时也能看出里面有多少 */
    fileCount: number;
    collapsed: boolean;
  }
  | {
    kind: "file";
    key: string;
    name: string;
    depth: number;
    file: SkillFileItem;
  };

type SkillFileDirNode = {
  name: string;
  key: string;
  dirs: Map<string, SkillFileDirNode>;
  files: SkillFileItem[];
};

function normalizeRelativePath(path: string): string {
  return String(path || "").trim().replace(/\\/g, "/").replace(/^\.\//, "").replace(/\/+$/, "");
}

function compareByName(left: { name: string }, right: { name: string }): number {
  return left.name.toLowerCase().localeCompare(right.name.toLowerCase());
}

function countFilesInDir(dir: SkillFileDirNode): number {
  let count = dir.files.length;
  for (const child of dir.dirs.values()) {
    count += countFilesInDir(child);
  }
  return count;
}

/**
 * 把附加文件拍成树状列表的行：同层目录在前、文件在后，都按名字排序；
 * 目录默认收起，只有列进 `expandedDirKeys` 的才展开出子行。
 */
export function buildSkillFileTreeRows(
  files: SkillFileItem[] | undefined,
  expandedDirKeys: ReadonlySet<string> = new Set(),
): SkillFileTreeRow[] {
  const root: SkillFileDirNode = { name: "", key: "", dirs: new Map(), files: [] };
  for (const file of files || []) {
    const relativePath = normalizeRelativePath(file.relativePath || file.name);
    if (!relativePath) continue;
    const segments = relativePath.split("/").filter(Boolean);
    const fileName = segments.pop() || relativePath;
    let node = root;
    let prefix = "";
    for (const segment of segments) {
      prefix = prefix ? `${prefix}/${segment}` : segment;
      let child = node.dirs.get(segment);
      if (!child) {
        child = { name: segment, key: prefix, dirs: new Map(), files: [] };
        node.dirs.set(segment, child);
      }
      node = child;
    }
    node.files.push({ ...file, name: String(file.name || "").trim() || fileName, relativePath });
  }

  const rows: SkillFileTreeRow[] = [];
  const walk = (node: SkillFileDirNode, depth: number) => {
    const dirs = Array.from(node.dirs.values()).sort(compareByName);
    for (const dir of dirs) {
      const collapsed = !expandedDirKeys.has(dir.key);
      rows.push({
        kind: "dir",
        key: dir.key,
        name: dir.name,
        depth,
        fileCount: countFilesInDir(dir),
        collapsed,
      });
      if (!collapsed) {
        walk(dir, depth + 1);
      }
    }
    for (const file of Array.from(node.files).sort(compareByName)) {
      rows.push({ kind: "file", key: file.relativePath, name: file.name, depth, file });
    }
  };
  walk(root, 0);
  return rows;
}
