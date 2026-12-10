import { describe, expect, it } from "vitest";
import {
  DELEGATE_MODEL_ROLE_QUICK,
  DELEGATE_MODEL_ROLE_SESSION,
  delegateModelCustomIdOf,
  delegateModelOptionFromStorage,
  delegateModelRawIdOf,
} from "./persona-delegate-model";

/**
 * 守卫：人格「缺省模型」的存储映射只有这一份。
 *
 * 人格能力页与子智能体页共用它；两处各写一遍时，改一处漏一处会让界面把
 * `role:quick` 读成「自定义」——用户看到的是选中项跳档，而不是报错。
 */
describe("人格缺省模型的存储映射", () => {
  it("空值与空数组都按跟随会话解释", () => {
    expect(delegateModelOptionFromStorage(undefined)).toBe("follow_session");
    expect(delegateModelOptionFromStorage(null)).toBe("follow_session");
    expect(delegateModelOptionFromStorage([])).toBe("follow_session");
    expect(delegateModelOptionFromStorage([""])).toBe("follow_session");
  });

  it("三个哨兵值各自落到对应档位", () => {
    expect(delegateModelOptionFromStorage([DELEGATE_MODEL_ROLE_SESSION])).toBe("follow_session");
    expect(delegateModelOptionFromStorage([DELEGATE_MODEL_ROLE_QUICK])).toBe("quick");
    expect(delegateModelOptionFromStorage(["role:expert"])).toBe("follow_session");
  });

  it("具体模型 id 归到自定义档，并且能被原样读回", () => {
    expect(delegateModelOptionFromStorage(["prov_1::model_x"])).toBe("custom");
    expect(delegateModelCustomIdOf(["prov_1::model_x"])).toBe("prov_1::model_x");
    expect(delegateModelRawIdOf(["prov_1::model_x"])).toBe("prov_1::model_x");
  });

  it("哨兵值不算自定义模型", () => {
    expect(delegateModelCustomIdOf([DELEGATE_MODEL_ROLE_SESSION])).toBe("");
    expect(delegateModelCustomIdOf([DELEGATE_MODEL_ROLE_QUICK])).toBe("");
  });

  it("只取第一项，前后空白裁掉", () => {
    expect(delegateModelRawIdOf(["  role:quick  ", "another"])).toBe("role:quick");
    expect(delegateModelOptionFromStorage(["  role:quick  ", "another"])).toBe("quick");
  });
});
