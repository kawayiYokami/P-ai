<template>
  <!-- 队员弹层列表：头像 + 名字 + 右侧状态。行规格由 PanelListRow 定死。 -->
  <div class="flex flex-col gap-0.5">
    <PanelListRow
      v-for="member in members"
      :key="memberId(member)"
      :label="memberLabel(member)"
      :title="memberLabel(member)"
      @select="selectMember(member)"
    >
      <template #avatar>
        <span class="flex size-4 shrink-0 items-center justify-center">
          <img
            v-if="avatarUrl(member)"
            :src="avatarUrl(member)"
            :alt="memberLabel(member)"
            class="size-4 rounded-full object-cover"
          />
          <span
            v-else-if="memberInitials(member)"
            class="flex size-4 items-center justify-center rounded-full bg-primary/80 text-micro text-primary-content"
          >{{ memberInitials(member) }}</span>
          <span
            v-else
            class="flex size-4 items-center justify-center rounded-full bg-base-200 text-base-content/50"
          >
            <AppIcon name="user-round" class="h-3 w-3" aria-hidden="true" />
          </span>
        </span>
      </template>
      <template #trailing>
        <span
          v-if="activeIssue(member)"
          class="min-w-0 flex-1 truncate text-xs text-base-content/50"
          :title="workingOnLabel(member)"
        >{{ workingOnLabel(member) }}</span>
        <span
          v-if="!activeIssue(member)"
          class="badge badge-xs shrink-0"
          :class="memberStateChip(member)"
        >{{ memberStateLabel(member) }}</span>
        <AppLoading
          v-if="memberBusy(member)"
          size="xs"
          class="shrink-0 text-base-content/60"
          :label="t('chat.teamMember.busy')"
        />
      </template>
    </PanelListRow>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import AppLoading from "../../shared/components/AppLoading.vue";
import PanelListRow from "../../shared/components/PanelListRow.vue";
import { conversationRuntimeBusy } from "../utils/conversation-item-display";
import { resolveConversationDisplayTitle } from "../utils/conversation-title";
import type { TeamMemberActiveIssue, TeamMemberTileItem } from "./team-member-tile";

const props = withDefaults(defineProps<{
  members?: TeamMemberTileItem[];
  avatarUrlMap?: Record<string, string>;
}>(), {
  members: () => [],
  avatarUrlMap: () => ({}),
});

const { t, locale } = useI18n();

const emit = defineEmits<{
  (e: "selectMember", conversationId: string): void;
}>();

function selectMember(member: TeamMemberTileItem) {
  const id = memberId(member);
  if (!id) return;
  emit("selectMember", id);
}

function memberId(member: TeamMemberTileItem): string {
  return String(member.conversationId || "").trim();
}

function memberLabel(member: TeamMemberTileItem): string {
  const rosterName = String(member.teamName || "").trim();
  if (rosterName) return rosterName;
  const personaName = String(member.agentName || "").trim();
  if (personaName) return personaName;
  return resolveConversationDisplayTitle(
    {
      conversationId: member.conversationId,
      title: member.title,
      summaryTitle: member.summaryTitle,
      updatedAt: member.updatedAt,
      lastMessageAt: member.lastMessageAt,
      teamName: member.teamName,
      agentName: member.agentName,
    },
    { locale: locale.value, untitledLabel: t("chat.untitledConversation") },
  );
}

function avatarUrl(member: TeamMemberTileItem): string {
  const agentId = String(member.agentId || "").trim();
  if (!agentId) return "";
  return String(props.avatarUrlMap?.[agentId] || "").trim();
}

function memberPersonName(member: TeamMemberTileItem): string {
  return String(member.agentName || member.teamName || "").trim();
}

function memberInitials(member: TeamMemberTileItem): string {
  const name = memberPersonName(member);
  if (!name) return "";
  const firstTwo = name.slice(0, 2);
  if (/^[A-Za-z]{2}/.test(firstTwo)) {
    return firstTwo.toUpperCase();
  }
  return name.charAt(0).toUpperCase();
}

function memberBusy(member: TeamMemberTileItem): boolean {
  return conversationRuntimeBusy(member.runtimeState as Parameters<typeof conversationRuntimeBusy>[0]);
}

const MEMBER_STATE_CHIP: Record<string, string> = {
  busy: "badge-primary",
  idle: "bg-base-content/15 text-base-content",
  error: "badge-error",
};

function activeIssue(member: TeamMemberTileItem): TeamMemberActiveIssue | null {
  const issue = member.activeIssue;
  if (!issue || !String(issue.status || "").trim()) return null;
  return issue;
}

function activeIssueNumber(member: TeamMemberTileItem): string {
  const issue = activeIssue(member);
  return issue ? `#${issue.number}` : "";
}

function workingOnLabel(member: TeamMemberTileItem): string {
  const issue = activeIssue(member);
  if (!issue) return "";
  const title = String(issue.title || "").trim();
  const target = title ? `${activeIssueNumber(member)} ${title}` : activeIssueNumber(member);
  return t("chat.teamMember.workingOn", { issue: target });
}

function memberState(member: TeamMemberTileItem): "busy" | "idle" | "error" {
  const raw = String(member.memberState || "").trim();
  return raw === "busy" || raw === "error" ? raw : "idle";
}

function memberStateChip(member: TeamMemberTileItem): string {
  return MEMBER_STATE_CHIP[memberState(member)];
}

function memberStateLabel(member: TeamMemberTileItem): string {
  return t(`chat.teamMember.state.${memberState(member)}`);
}
</script>
