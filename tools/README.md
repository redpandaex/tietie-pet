# `tools/` — 生图后处理脚本目录

用于处理 Codex 生成的原始角色序列帧，计划在素材到位后补齐以下脚本：

1. **自动抠图去底**：将纯绿幕/白底导出图清理为干净的 RGBA 透明通道（消除边缘白边/绿边）。
2. **统一画布与脚底基线对齐**：
   - 单熊序列帧统一为 `256×256` RGBA PNG，角色脚底对齐到 `y = 236`（留 20px 给地面阴影与 Q 弹形变）。
   - 双人贴贴序列帧（`hug` / `snack`）统一为 `384×256` RGBA PNG，脚底同样对齐到 `y = 236`。
3. **资源校验与清单检查**：核对 `assets/sprites.toml` 中引用的所有 PNG 路径与尺寸一致性。

详细生图规范与 Prompt 清单见 [docs/phase1-sprite-prompts.md](../docs/phase1-sprite-prompts.md)。
