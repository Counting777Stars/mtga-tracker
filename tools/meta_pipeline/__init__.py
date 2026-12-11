"""Phase 4B-1：MTGTop8 离线 Meta 快照管线（标准库实现，零第三方依赖）。

对外入口：

- CLI/主流程：:mod:`meta_pipeline.pipeline`
- 页面解析：:mod:`meta_pipeline.mtg_parse`
- 聚合：:mod:`meta_pipeline.aggregate`
- 输出 schema：:mod:`meta_pipeline.schema`
- 离线自测：``python tools/meta_pipeline/test_self.py`` 或 ``pipeline.py --self-test``
"""

__all__ = ["aggregate", "config", "fetcher", "fixture_site", "mtg_parse", "pipeline", "schema"]
