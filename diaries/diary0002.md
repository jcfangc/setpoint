# Setpoint Diary 0002：将 GitOps 收入 Reconciliation

## 1. 这次发生了什么

Setpoint 最初主要关注：

```text
Desired
   ↓
Reconcile
   ↓
Observed
```

也就是：

> 已经存在一个期望状态以后，系统如何持续观察现实，并使现实向期望状态收敛。

继续讨论后，我们意识到这里还缺了一层：

> **Desired 从哪里来？**

在 Kubernetes 生态中，这个问题通常交给 Argo CD、Flux 等 GitOps 工具。

于是实际部署链条变成：

```text
Git
 ↓
Argo CD Reconciliation
 ↓
Kubernetes Desired State
 ↓
Kubernetes Reconciliation
 ↓
Actual State
```

这里事实上存在两层状态收敛系统：

```text
Git → Kubernetes API

Kubernetes API → Runtime
```

如果 Setpoint 本身就是重新设计的 reconciliation runtime，那么没有必要机械复制这种分层。

因此 Setpoint 的范围向上游扩展：

> **Setpoint 不再只负责消费 Desired State，也开始负责从 Source 解析 Desired State。**

GitOps 因此不再被看作外挂系统，而成为 Setpoint 状态模型的自然入口。

---

## 2. 新的整体模型

Setpoint 当前的模型从：

```text
Desired
   ↓
Reconcile
   ↓
Observed
```

扩展为：

```text
Source
   ↓
Desired Revision
   ↓
Resource Store
   ↓
Reconcile
   ↓
Observed
```

Source 可以是：

```text
Git

API

Local
```

未来也可以增加其他来源。

因此 Git 不获得特殊地位。

它只是：

```text
Source<Desired>
```

的一种实现。

---

## 3. Source

新增核心抽象：

```text
Source
```

它的职责只有一个：

> 将某个外部来源解析为一个确定的 Desired Revision。

概念接口可以接近：

```rust
trait Source {
    async fn resolve(&self) -> Result<DesiredRevision>;
}
```

Source 不负责：

```text
启动容器

执行 rollout

删除旧实例

检查 readiness

修复 drift
```

这些仍然属于 Setpoint reconciliation。

Source 只回答：

```text
“当前希望系统处于什么状态？”
```

---

## 4. GitSource

第一种重要 Source：

```text
GitSource
```

它只需要描述：

```text
repository

reference

path
```

以及必要的访问凭据。

例如：

```text
GitSource
├── repository
├── reference
└── path
```

它解析：

```text
Git Commit
    ↓
CUE Evaluation
    ↓
Typed Resources
    ↓
Desired Revision
```

GitSource 不应该知道：

```text
containerd

scheduler

network

storage

rolling update
```

这些全部属于下游。

---

## 5. Desired Revision

GitOps 引入以后，Desired 不再只是一个瞬时状态。

它还应该拥有来源版本。

因此增加：

```text
DesiredRevision
```

概念上：

```text
DesiredRevision {
    source_revision
    resources
}
```

GitSource 中：

```text
source_revision = Git Commit
```

例如：

```text
commit 7fd81ac
        ↓
DesiredRevision A
```

之后：

```text
commit a12c39e
        ↓
DesiredRevision B
```

Setpoint 观察到：

```text
A → B
```

然后使用正常 reconciliation 将实际状态收敛到 B。

---

## 6. 为什么要把 GitOps 收进 Setpoint

原因并不是：

> Argo CD 不好，所以重新写一个 Argo CD。

而是：

> GitOps 的核心问题本身已经属于 reconciliation。

Argo CD 最核心的工作可以概括为：

```text
Git Desired
    !=
Cluster Desired

→ Sync
```

而 Setpoint 本来就在解决：

```text
Desired
    !=
Observed

→ Reconcile
```

如果重新设计整个系统，没有必要让两个独立 reconciliation engine 串联。

更自然的模型是：

```text
Git
 ↓
Desired
 ↓
Reconcile
 ↓
Observed
```

Git 只负责提供 Desired。

Setpoint 负责剩下所有收敛过程。

---

## 7. Self-Heal 不再是独立功能

在 Argo CD 中：

```text
selfHeal
```

是一个显式功能。

但在 Setpoint 中，如果：

```text
Desired = X

Observed = Y
```

且：

```text
X != Y
```

那么系统本来就应该重新执行 reconciliation。

否则：

> Setpoint 根本没有完成自己的基本职责。

因此 Setpoint 不需要：

```text
selfHeal: true
```

这种额外概念。

Self-healing 是 reconciliation 的自然性质。

---

## 8. Prune 不再是独立功能

Git 中删除一个资源时：

```text
Revision A:
    Application
    Workload A
    Workload B

Revision B:
    Application
    Workload A
```

Setpoint 不需要专门执行：

```text
prune Workload B
```

因为新的 Desired Revision 中已经不存在：

```text
Workload B
```

如果它原本由 Application ownership tree 管理：

```text
Application
    owns
      ↓
Workload B
```

那么正常 lifecycle 机制即可：

```text
Desired ownership disappears
        ↓
Deleting
        ↓
Finalize
        ↓
GC
```

因此：

> **Prune 是 ownership + reconciliation 的自然结果。**

不需要成为 GitOps 特殊机制。

---

## 9. Rollback 也不需要独立引擎

假设：

```text
Revision A
    ↓
Revision B
```

部署 B 后发现问题。

Rollback 可以只是：

```text
DesiredRevision = A
```

对于 reconciliation system：

```text
A → B
```

和：

```text
B → A
```

没有本质区别。

都是：

```text
Desired changed
↓
Reconcile
```

因此 Setpoint 不准备引入：

```text
Rollback Engine
```

这种特殊系统。

Rollback 只是一次新的 desired-state change。

---

## 10. GitOps 不应该成为一个大盒子

Setpoint 不准备出现：

```text
GitOpsManager
GitOpsController
GitOpsRuntime
```

这种巨大独立子系统。

更希望保持：

```text
Sources
├── GitSource
├── ApiSource
└── LocalSource

        ↓

DesiredRevision

        ↓

normal Setpoint reconciliation
```

GitOps 的存在感应该尽量小。

因为它解决的只是：

> Desired State 的来源和版本。

不是另一套资源控制模型。

---

## 11. 为什么不直接兼容 Argo CD

因为 Argo CD 的职责远远超过：

```text
Git → Desired State
```

它必须适配整个 Kubernetes 世界。

因此需要支持：

```text
arbitrary Kubernetes manifests

Helm

Kustomize

Jsonnet

CRD

custom health checks

diff customization

resource tracking

Server-Side Apply

field ownership

sync hooks

sync waves

ApplicationSet

multi-cluster

Projects

RBAC

SSO

UI

notifications

plugins
```

这些复杂性很多并不是 GitOps 问题本身。

它们来自：

> Argo CD 必须兼容 Kubernetes 已经存在的巨大生态。

Setpoint 没有这个义务。

---

## 12. 拒绝任意 Kubernetes Manifest

Setpoint 不准备把：

```text
arbitrary Kubernetes object
```

作为 GitSource 的输入模型。

也就是说不做：

```text
Git
 ↓
任意 YAML
 ↓
Setpoint 猜它是什么意思
```

而是：

```text
Git
 ↓
CUE
 ↓
Setpoint Typed Resource
```

只有 Setpoint 真正理解的资源才能进入 Desired Revision。

例如：

```text
Application

Workload

Instance

Service

Volume
```

以及未来正式增加的其他类型。

这样 Setpoint 不需要重新承担：

```text
OpenAPI

unstructured object

unknown CRD

dynamic health semantics

arbitrary patch semantics
```

等问题。

---

## 13. 第一阶段拒绝 Helm

Setpoint 第一阶段不支持：

```text
Helm
```

不是因为 Helm 本身无法使用，而是因为支持 Helm 意味着：

```text
Setpoint
↓
必须理解 Helm versions
↓
必须渲染 Chart
↓
必须处理 values
↓
必须兼容模板函数
↓
必须接受生成出的 arbitrary Kubernetes YAML
```

这会重新把 Kubernetes 的历史模型带进 Setpoint。

Setpoint 更希望：

```text
CUE
```

成为 canonical declaration language。

未来可以提供：

```text
helm → Setpoint import
```

或者：

```text
k8s yaml → Setpoint import
```

用于一次性迁移。

但不希望旧格式成为 Setpoint runtime 的永久 contract。

---

## 14. 同样拒绝 Kustomize / Jsonnet 兼容层

理由相同。

不增加：

```text
KustomizeSource

HelmSource

JsonnetSource

YamlSource
```

再让不同 source 最终产生 arbitrary object。

Setpoint 的 Source abstraction 不应该退化成：

```text
“任何东西只要能输出 YAML 都可以。”
```

Source 最终必须产生：

```text
Typed Desired Resources
```

这是边界。

---

## 15. 对 Sync Hooks 保持警惕

Argo CD 支持类似：

```text
PreSync

Sync

PostSync

SyncFail
```

的执行阶段。

这些机制解决真实需求。

但它们本质上开始引入：

```text
先执行 A

再执行 B

成功后执行 C
```

这种 workflow semantics。

而 Setpoint 的核心哲学是：

> 状态优先于命令。

因此第一阶段拒绝复制：

```text
PreSync / PostSync
```

这种通用 hook 模型。

如果未来出现真实需求，应首先尝试把它表达成：

```text
Resource Dependency

Readiness Condition

Desired State
```

而不是立即增加一个命令式工作流逃生口。

---

## 16. 对 Sync Waves 保持相同态度

类似：

```text
wave 0

wave 1

wave 2
```

表达的是：

> 按人为指定的顺序执行部署。

Setpoint 更希望描述：

```text
Database Ready
      ↓
API allowed to converge
      ↓
API Ready
      ↓
Frontend allowed to converge
```

即：

```text
condition
```

而不是：

```text
ordering number
```

当前还没有正式决定 Setpoint 的 dependency model。

但第一阶段明确不复制：

```text
integer sync wave
```

作为基础机制。

---

## 17. 拒绝 ApplicationSet 作为第一阶段抽象

ApplicationSet 解决的是：

```text
根据模板批量生成 Applications
```

例如：

```text
多个 cluster

多个 environment

多个 repository

矩阵组合
```

这是很有用的运维能力。

但 Setpoint 当前不需要提前承担。

如果未来出现重复资源生成需求，可以优先利用：

```text
CUE composition

CUE constraints

CUE generation
```

解决声明侧问题。

只有在 CUE 无法合理表达时，再考虑引入新的 Setpoint 概念。

---

## 18. 拒绝把 UI / SSO / RBAC 与 GitOps 核心绑定

Argo CD 同时还是一个完整产品，因此拥有：

```text
Web UI

CLI

SSO

RBAC

Projects

Repository Credential Management

Notifications
```

这些可能未来都对 Setpoint 有价值。

但它们不属于：

```text
Git → Desired Revision
```

这个核心抽象。

因此此次范围扩展并不意味着 Setpoint 现在要同时实现：

```text
Argo CD UI

Argo CD account system

Argo CD project system
```

这些以后按实际需求独立设计。

---

## 19. CUE 在 Source 层的位置

当前预想中的 GitSource pipeline：

```text
Git Repository
      ↓
checkout Revision
      ↓
CUE Evaluation
      ↓
Setpoint Schema Validation
      ↓
Typed Resource Graph
      ↓
Desired Revision
```

因此：

```text
Git
```

解决版本化和协作。

```text
CUE
```

解决声明、组合和约束。

```text
Setpoint
```

解决资源生命周期与状态收敛。

三者职责保持分离。

---

## 20. 更新后的 Setpoint 总体结构

Setpoint 当前可以理解为：

```text
                    Sources
            ┌─────────┼─────────┐
            │         │         │
           Git       API      Local
            │         │         │
            └─────────┼─────────┘
                      ▼
              Desired Revision
                      │
                      ▼
                Resource Store
                      │
                      ▼
               Reconciliation
                      │
             ┌────────┼────────┐
             ▼        ▼        ▼
          Runtime   Network   Storage
             │
             └────────┬────────┘
                      ▼
                Observed State
                      │
                      └────────────↺
```

GitOps 不再位于 Setpoint 之外。

但 Git 也不进入 reconciliation 核心。

它只是 Source。

---

## 21. 这次扩展实际上是向上游扩展

Diary 0001 主要讨论：

```text
Desired
      ↓
Runtime
```

即：

> Setpoint 如何让现实服从期望状态。

Diary 0002 增加的是：

```text
Source
      ↓
Desired
```

即：

> Setpoint 如何获得期望状态。

因此这是一次明确的**向上游扩展**。

Setpoint 的职责从：

```text
reconciliation runtime
```

开始向：

```text
desired-state runtime
```

扩展。

但核心仍然是同一个状态模型。

---

## 22. 继承什么

此次设计继续遵循一个重要原则：

> **继承已经证明正确的问题模型，拒绝继承为历史兼容产生的大量具体机制。**

从 Argo CD 继承的问题模型：

```text
Git 可以作为 Desired State 的权威来源

Desired 应该具有 revision

Source 更新应自动触发 reconciliation

系统应该检测并修复 drift

历史 revision 应可恢复

Git 与实际运行状态之间应该持续收敛
```

这些都是值得继承的。

---

## 23. 拒绝继承什么

此次明确拒绝把以下机制直接复制进 Setpoint：

```text
arbitrary Kubernetes manifest compatibility

Helm runtime compatibility

Kustomize runtime compatibility

Jsonnet runtime compatibility

generic manifest plugins

Server-Side Apply compatibility

Kubernetes diff semantics

custom CRD health semantics

sync hooks

sync waves

ApplicationSet

Kubernetes Projects abstraction

kubectl compatibility

Argo CD API compatibility

Argo CD UI compatibility
```

这些机制未来如果暴露出对应的真实问题，再从问题本身重新设计。

不因为：

```text
Argo CD 有
```

就默认：

```text
Setpoint 也必须有
```

---

## 24. 当前新的核心抽象

Diary 0001：

```text
Resource<T>

Desired<T>

Observed<T>

Revision

Owner<T>

Ref<T>

Watch<T>

Reconcile

Plan

Finalize

Driver
```

Diary 0002 增加：

```text
Source

GitSource

DesiredRevision
```

其中：

```text
Source
    提供期望状态

DesiredRevision
    表示某个确定版本的期望状态

Reconcile
    使现实向该期望状态收敛
```

完整链条因此变成：

```text
Source
   ↓
DesiredRevision
   ↓
Desired<T>
   ↓
Reconcile
   ↓
Observed<T>
```

---

## 25. 当前原则更新

Setpoint 当前原则增加以下内容：

```text
GitOps 是 Desired Source，不是第二套 Reconciliation

Git 是 Source，不是特殊核心

Source 只产生 Typed Desired Resources

Git revision 映射到 Desired Revision

Self-Heal 是 Reconciliation 的自然性质

Prune 是 Ownership/Lifecycle 的自然性质

Rollback 是 Desired Revision 的变化

CUE 是 canonical declaration language

旧格式优先通过 import 迁移，而不是 runtime compatibility

条件依赖优先于人为执行顺序

状态模型优先于 Hook Workflow

先理解历史机制解决的问题，再决定是否需要新的实现
```

其中最重要的一条仍然是：

> **继承已经证明正确的问题模型，拒绝继承为历史兼容产生的大量具体机制。**

Setpoint 不试图成为：

```text
Kubernetes + Argo CD
```

的 Rust 翻译版。

它试图重新回答：

> 如果 Desired State、GitOps 和 Reconciliation 从一开始就是同一个系统的一部分，我们还真正需要哪些抽象？