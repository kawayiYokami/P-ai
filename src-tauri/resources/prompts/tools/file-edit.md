改已有文件前先用 read 读清目标上下文，再决定局部替换还是整写，避免盲写覆盖或子串失配。
已有文件只需改局部内容时优先用 update，仅新建文件或整篇重写才用 write，只换路径用 move，不可恢复的清理才用 delete。
写或改文件一律走 write、update、delete、move 四件套，禁止在 exec 里用 cat、echo、重定向、heredoc 或脚本写文件。
文件改动完成后，按需用 read 复核关键片段或运行最小相关检查自校验。
