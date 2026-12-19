import type { AppConfig } from "../../types/app";

/** 引导页的稳定身份，不写死成仅 5 个值的联合，便于以后加页。 */
export type OnboardingPageId = string;

export interface OnboardingPageDefinition {
  id: OnboardingPageId;
  titleKey: string;
  descriptionKey: string;
  /** 可选适用范围判定，缺省表示全部适用。 */
  isApplicable?: (config: AppConfig) => boolean;
}

/** 现有 5 页的注册表，顺序保持 language → theme → names → models → memory。 */
export const ONBOARDING_PAGES: readonly OnboardingPageDefinition[] = [
  {
    id: "language",
    titleKey: "onboarding.steps.language.title",
    descriptionKey: "onboarding.steps.language.description",
  },
  {
    id: "theme",
    titleKey: "onboarding.steps.theme.title",
    descriptionKey: "onboarding.steps.theme.description",
  },
  {
    id: "names",
    titleKey: "onboarding.steps.names.title",
    descriptionKey: "onboarding.steps.names.description",
  },
  {
    id: "models",
    titleKey: "onboarding.steps.models.title",
    descriptionKey: "onboarding.steps.models.description",
  },
  {
    id: "memory",
    titleKey: "onboarding.steps.memory.title",
    descriptionKey: "onboarding.steps.memory.description",
  },
];

/** 老用户基线：通过旧版首次启动时视作这 5 页都已完成。 */
export const LEGACY_COMPLETED_ONBOARDING_PAGES: readonly string[] = [
  "language",
  "theme",
  "names",
  "models",
  "memory",
];
