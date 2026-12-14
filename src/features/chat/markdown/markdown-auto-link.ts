export type MarkdownAutoLinkMatch = {
  start: number;
  end: number;
  href: string;
};

// 裸 URL 的终止字符：空白、尖括号、半角括号，以及不会出现在 URL 里的全角标点。
// 缺了全角标点会把「http://127.0.0.1:5173/，后端」整段吞成链接。
const BARE_URL_BODY = "[^\\s<>()，。、；：！？「」『』【】《》〈〉…—～·]+";

const AUTO_LINK_PATTERN = new RegExp(
  `<((?:(?:https?:\\/\\/|file:\\/\\/\\/)[^\\s<>\\r\\n]+|(?:[A-Za-z]:[\\\\/]|\\\\)[^<>\\r\\n]+))>|(?<!<)((?:https?:\\/\\/|file:\\/\\/\\/)${BARE_URL_BODY})`,
  "g",
);

// 裸 URL 尾部常紧跟句读（`见 https://example.com, 然后`），这些字符保留在正文里。
const TRAILING_PUNCTUATION = /[.,;:!?'"，。、；：！？]+$/;

export function findNextMarkdownAutoLink(input: string, from: number): MarkdownAutoLinkMatch | null {
  AUTO_LINK_PATTERN.lastIndex = from;
  const match = AUTO_LINK_PATTERN.exec(input);
  if (!match) return null;

  const isBracketed = Boolean(match[1]);
  let end = match.index + match[0].length;
  let href = String(match[1] || match[2] || "");
  if (!isBracketed) {
    const trimmed = href.replace(TRAILING_PUNCTUATION, "");
    end -= href.length - trimmed.length;
    href = trimmed;
  }
  href = href.trim();

  return {
    start: match.index,
    end,
    href,
  };
}
