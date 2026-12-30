<script lang="ts">
/**
 * 本地路径文本：把正文里的绝对路径画成可点击链接，点击事件由外层已有的
 * `assistantLinkClick` 链路接住（`a[href]` / `data-href` 口径与消息正文一致）。
 *
 * 用渲染函数而不是模板：外层是 `<pre>`，模板编译会在片段之间插入空白文本节点，
 * 缩进与换行会被改掉。
 */
import { defineComponent, h } from "vue";
import { splitLocalPathSegments } from "../utils/tool-result-linkify";

export default defineComponent({
  name: "LocalPathText",
  props: {
    text: { type: String, default: "" },
    /** 只把「整段就是一条路径」的文本画成链接（参数值用） */
    whole: { type: Boolean, default: false },
  },
  setup(props) {
    return () =>
      splitLocalPathSegments(props.text, { whole: props.whole }).map((segment) =>
        segment.type === "path"
          ? h(
              "a",
              {
                class: "pai-local-path",
                href: segment.path,
                "data-href": segment.path,
                title: segment.text,
              },
              segment.text,
            )
          : segment.text,
      );
  },
});
</script>

<style scoped>
.pai-local-path {
  color: inherit;
  text-decoration: underline;
  text-decoration-style: dotted;
  text-underline-offset: 2px;
  cursor: pointer;
}
.pai-local-path:hover {
  text-decoration-style: solid;
}
</style>
