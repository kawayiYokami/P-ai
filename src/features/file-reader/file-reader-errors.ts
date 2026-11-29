/**
 * 阅读器打开失败里属于「目标已经不在了」的那一类。
 *
 * 判据是后端 `read_file_reader_file_inner` 的固定文案（`desktop_tools.rs`：
 * `文件不存在：{path}`）——同一个仓库、固定中文，不随 locale 变。用类型区分是为了让
 * 调用方能够「静默 + 一条会消失的提示」，而不是把读取失败一律摆成事故。
 */
export const FILE_MISSING_ERROR_HINT = "文件不存在";

export class FileReaderMissingFileError extends Error {
  readonly path: string;

  constructor(path: string) {
    super(`${FILE_MISSING_ERROR_HINT}：${path}`);
    this.name = "FileReaderMissingFileError";
    this.path = path;
  }
}
