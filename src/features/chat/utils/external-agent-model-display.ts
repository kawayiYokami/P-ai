/**
 * 外部模型行显示的取值优先级。
 *
 * 口径与后端 `read_conversation_external_binding` 一致：
 * 1. 刚在本会话里切过（本地覆盖）——立刻回显，不等会话列表刷新；
 * 2. 宿主直接给了会话级信息（追问/队员面板从会话快照拿）——以它为准；
 * 3. 会话列表里这条会话有绑定记录——用会话记录的模型；
 * 4. 都没有——才用人格上的默认值。
 *
 * 第 3 步为什么必须排在人格前面：模型与档位属于会话，人格那份只是新建会话时的默认值。
 * 反过来取会让「在会话里换过模型」在界面上弹回旧值，用户以为没生效，实际后端已经按会话跑了。
 *
 * `bindingPresent` 单独存在的原因：「会话里显式选了外部智能体默认模型」与「从没选过」都表现为
 * 模型为空，只看模型值会把前者误判成后者、回落到人格默认。
 */

export type ExternalModelOverride = {
  conversationId: string;
  model: string | null;
  /**
   * 本次显式改了档位才给值。
   * `undefined` 表示这次只换了模型、没动档位——此时档位要沿用下一级的判定，
   * 不能当成「清空」（后端换模型时本来就保留会话原档位，显示成空会与执行错位）。
   */
  thinkingLevel?: string | null;
};

export type ExternalModelDisplayInput = {
  conversationId: string;
  /** 刚切过的本地覆盖：只在同一条会话上生效 */
  override?: ExternalModelOverride | null;
  /** 宿主显式给出的会话级绑定信息；`undefined` 表示宿主没提供这一路 */
  sessionBindingPresent?: boolean;
  sessionModel?: string | null;
  sessionThinkingLevel?: string | null;
  /** 会话列表里那条会话项的绑定信息 */
  summaryBindingPresent?: boolean;
  summaryModel?: string | null;
  summaryThinkingLevel?: string | null;
  /** 人格上的默认值 */
  personaModel?: string | null;
  personaThinkingLevel?: string | null;
};

const normalize = (value?: string | null): string | null => String(value || "").trim() || null;

export function resolveExternalModelDisplay(input: ExternalModelDisplayInput): {
  model: string | null;
  thinkingLevel: string | null;
} {
  const resolved = resolveFromSessionAndPersona(input);
  const override = input.override;
  if (!override || override.conversationId !== input.conversationId) {
    return resolved;
  }
  return {
    model: normalize(override.model),
    thinkingLevel: override.thinkingLevel === undefined
      ? resolved.thinkingLevel
      : normalize(override.thinkingLevel),
  };
}

/** 第 2～4 级：宿主会话值 > 会话列表 > 人格默认。 */
function resolveFromSessionAndPersona(input: ExternalModelDisplayInput): {
  model: string | null;
  thinkingLevel: string | null;
} {
  if (input.sessionBindingPresent !== undefined) {
    if (input.sessionBindingPresent) {
      return {
        model: normalize(input.sessionModel),
        thinkingLevel: normalize(input.sessionThinkingLevel),
      };
    }
    return {
      model: normalize(input.personaModel),
      thinkingLevel: normalize(input.personaThinkingLevel),
    };
  }
  if (input.summaryBindingPresent) {
    return {
      model: normalize(input.summaryModel),
      thinkingLevel: normalize(input.summaryThinkingLevel),
    };
  }
  return {
    model: normalize(input.personaModel),
    thinkingLevel: normalize(input.personaThinkingLevel),
  };
}
