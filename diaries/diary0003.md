# Setpoint Diary 0003：近邻调查、设计收缩与实现路线

## 1. 为什么做这次调查

Diary 0001 和 0002 之后，Setpoint 已经形成了一套相对清晰的方向：

```text
Source
  ↓
DesiredRevision
  ↓
Typed Resource
  ↓
Reconcile
  ↓
Observed

       +

Owner / Ref
       +
Finalize
       +
GC
```

但在真正开始实现之前，需要先回答一个很现实的问题：

> 我们是不是只是因为没有充分了解现有系统，而重新发明一个已经存在的编排器？

因此进行了两轮检索。

第一轮检查：

```text
Rust orchestrator
轻量 Kubernetes 替代品
Reconciliation
GitOps
CUE
Source abstraction
```

第二轮继续检查：

```text
single-owner lifecycle
ownership graph
distributed GC
finalizer
persistent async cleanup
resource parent/child
typed ownership
```

结论不是：

```text
“没人做过，所以我们原创。”
```

而是更有价值的：

> **几乎所有单独的问题都有成熟前人经验，但目前没有发现一个系统恰好采用我们现在希望验证的整套取舍。**

因此 Setpoint 的目标需要进一步收紧。

---

# 2. 第一轮调查：编排器本身并不缺

## 2.1 Nomad：Reconciliation 与 Scheduler 的第一参考对象

Nomad 是必须认真研究的对象。

Nomad 中：

```text
Job
=
Desired State
```

Node / Allocation 则体现实际运行状态。

当 desired state 或 emergent state 变化时，Nomad 创建 Evaluation，scheduler 对比期望与现实，最后产生 allocation plan，决定：

```text
create
update
migrate
stop
```

哪些 allocation。Nomad 甚至明确采用 optimistic concurrency：多个 scheduler 可以并行地产生 plan，再由 leader 的 plan queue 检测资源竞争并接受、部分接受或拒绝。

这意味着我们之前讨论的：

```text
Desired
+
Observed
↓
Plan
```

绝对不是 Setpoint 的原创。

而且 Nomad 已经把这套模型打磨成生产系统。

### 因此直接参考

Setpoint 的以下部分应该优先研究 Nomad，而不是自己凭感觉发明：

```text
Evaluation / work queue

Plan

scheduler feasibility

scheduler ranking

optimistic scheduling

blocked work

node failure handling

allocation lifecycle

job revision
```

Nomad 还明确区分 Job 的 desired state 与 Allocation 的 client state，非常值得参考。

---

# 3. Orca：最直接的产品近邻

第一轮搜索中最值得警惕的是 Orca。

Orca 是一个 Rust 编写的小型集群 orchestrator，目标规模约为 2–20 个节点。

它已经拥有：

```text
Rust

Control Plane + Agent

Docker + Wasm

Raft

Scheduler

Declarative Reconciliation

Self-Healing

Git push deployment

TOML configuration

no YAML empire
```

当前版本甚至已经支持把一个配置目录持续作为期望状态：

```text
新增配置 → create
修改配置 → update
删除配置 → prune
```

并持续让集群收敛。

它的内部结构也相当直接：

```text
orca-core
orca-agent
orca-control
orca-proxy
...
```

其中 `orca-control` 已包含 reconciler、scheduler 和 Raft；Runtime 被抽象成一个简单 trait。

### 这意味着

下面这些不能再作为 Setpoint 的存在理由：

```text
“Rust 写 orchestrator”

“比 Kubernetes 小”

“内置 GitOps”

“不要 YAML”

“self-healing”

“单二进制”

“适合小集群”
```

这些已经有人做。

如果 Setpoint 最后只是：

```text
Orca
+
CUE
+
另一套 CLI
```

那没有多少继续做的意义。

### Orca 应该怎么参考

把它当作：

> **功能基线和工程规模参考。**

重点看：

```text
一个实用小型 orchestrator 最后需要多少代码

control / agent 如何拆分

runtime trait 多小才够用

Raft 和 state store 怎么接

最早需要哪些运维功能
```

但不要把它当架构上的最终答案。

Setpoint 真正要验证的是比 Orca 更底层的 resource/lifecycle model。

---

# 4. KubeVela：CUE + 编排也不是空白

KubeVela 已经把 CUE 放进一个成熟的 application control plane。

它的核心 controller 包含：

```text
Application reconciliation

revision storage

CUE execution

garbage collection

workflow orchestration
```

并且明确以 declarative application API 为主要抽象。

所以：

```text
CUE
+
Application
+
Reconciliation
```

也不是 Setpoint 的原创组合。

不过 KubeVela 做了一个和我们不同的关键选择：

```text
KubeVela
    ↓
Kubernetes
```

它明确认为 Kubernetes 已经是经过验证的 control-plane substrate，因此把 CUE/OAM 的模型构建在 Kubernetes 上。

Setpoint 想问的是另一件事：

> 如果连 substrate 本身都重新设计，还需要多少 Kubernetes 的机制？

### KubeVela 应该直接参考

```text
CUE evaluation

Application abstraction

revision

声明组合

配置与平台能力分离
```

### 同时把它当作警示

KubeVela 已经逐渐拥有：

```text
workflow
pipeline
addon
multi-cluster
Terraform integration
Argo CD integration
Flux integration
```

这说明一个“可编程 application control plane”非常容易膨胀成平台。

Setpoint 应警惕重走这条路。

---

# 5. Flux：Source 抽象基本已经帮我们设计过了

Diary 0002 提出的：

```text
Source
├── Git
├── OCI
├── ...
    ↓
DesiredRevision
```

方向是对的，但不是新思想。

Flux 的 source-controller 已经明确将自己的职责定义为：

> 为 artifact acquisition 提供统一接口。

它负责：

```text
验证 Source

认证

检测变化

拉取资源

生成标准 Artifact

用 SHA / version / timestamp 标识 Artifact

通知下游 Source 已改变
```

而且 GitRepository、OCIRepository、Bucket 等都统一进入 Source 模型。

### 所以这里直接拿来主义

Setpoint 的 Source 层应该认真参考 Flux：

```text
Source identity

revision identity

fetch lifecycle

source authentication

source change notification

artifact immutability

source error/status
```

但 Setpoint 的下游不同：

```text
Flux:

Source
 ↓
Artifact
 ↓
Kustomize / Helm / YAML
 ↓
Kubernetes


Setpoint:

Source
 ↓
DesiredRevision
 ↓
Typed Resource Graph
 ↓
Setpoint Reconciliation
```

区别不在 Source 本身。

区别在 Source 解析完成之后。

---

# 6. Rūsternetes：最明确的反面路线参考

Rūsternetes 是一个相当直接的：

> Kubernetes in Rust

项目。

它已经实现大量 Kubernetes API server、controller、scheduler、kubelet、kube-proxy 行为，并且主动跑 Kubernetes 官方 conformance tests。当前仓库声明已有 21 万行以上 Rust、31 个 controller、3100 多个测试。

这非常适合作为一个成本样本：

```text
保留 Kubernetes semantics
+
换成 Rust
```

意味着什么。

Setpoint 不应该走这条路线。

它可以用于回答：

> 为了 Kubernetes compatibility，我们到底要实现多少东西？

每当 Setpoint 想复制某个 Kubernetes 特性时，都可以去 Rūsternetes 看看：

```text
为了真正兼容它，需要付多少工程成本？
```

---

# 7. Meta Orchestrator：Reactor 模型参考

Meta Quest 也开源了一个 Rust 的 declarative resource management framework。

它采用 reactor model，强调：

```text
declarative

centralized

predictable

event-driven
```

来管理 Linux 系统资源。

它不是一个 container cluster orchestrator，因此与 Setpoint 的产品目标不同。

但以后设计：

```text
event
↓
evaluation
↓
reaction
```

这类内部 runtime 时值得研究。

---

# 8. 第一轮之后的结论

以下东西全部不应再被当作 Setpoint 的创新：

```text
Reconciliation

Desired / Observed

Plan

Rust orchestrator

轻量集群编排

内置 GitOps

Self-Healing

CUE orchestration

Source abstraction

Resource Revision
```

我们的方向必须进一步往底层收缩。

---

# 9. 第二轮调查：Ownership 也不是从零开始

最初我们认为一个很有辨识度的方向是：

```text
每个 Resource 最多一个 owner

共享关系只能使用 Ref

owner 删除
↓
owned subtree 删除

删除过程
=
persistent async Drop
```

这仍然是很好的设计方向。

但第二轮搜索发现：

> **其中很多组成部分，Kubernetes 实际上已经做了一半。**

---

# 10. Kubernetes 已经存在“单一 Controller Owner”

Kubernetes 的 `ownerReferences` 是数组，因此一个资源可以拥有多个 owner reference。

但是它另外定义了：

```text
controller: true
```

用于表示主要管理 controller。

而 controller-runtime 的 `SetControllerReference` 明确规定：

> 一个资源最多只能拥有一个 `controller: true` 的 OwnerReference。

如果已经有另一个 controller owner，再设置就返回 `AlreadyOwnedError`。

也就是说：

```text
single primary controller owner
```

这个思想并不是我们的原创。

Kubernetes 已经隐含存在：

```text
一个主要生命周期/控制 owner
+
其他非 controller owner references
```

只是它仍然把全部关系放在：

```text
metadata.ownerReferences[]
```

这个通用运行时结构里。

---

# 11. 我们真正想改变的是：把“惯例”提升为不变量

Kubernetes 当前是：

```text
ownerReferences: Vec<OwnerReference>
```

其中某一个可以：

```text
controller = true
```

API/runtime 再确保最多只有一个 controller owner。

Setpoint 希望更激进：

```text
owner: Option<ResourceId>
```

从数据模型开始就只有一个。

共享关系不能再借 ownerReferences 表达，而必须：

```text
Ref<T>
```

也就是：

```text
lifecycle ownership
```

与：

```text
dependency/reference
```

从类型层面分离。

所以差异不是：

> Setpoint 发明了 single owner。

而是：

> **Setpoint 尝试把 single lifecycle owner 从 Kubernetes 的 metadata convention 提升成整个 control plane 的结构性不变量。**

---

# 12. Kubernetes Finalizer 已经非常接近 Persistent Async Drop

Kubernetes 删除带 Finalizer 的资源时，不会立即移除对象。

API Server 会：

```text
设置 deletionTimestamp
保留对象
返回 Accepted
```

之后 controller 执行清理，直到 finalizer 被移除，对象才最终消失。

因此我们所谓：

```text
persistent async Drop
```

所解决的问题，本质上已经就是 Kubernetes Finalizer 解决的问题。

这个问题模型直接继承。

### 真正值得改的是表现形式

Kubernetes Finalizer 是：

```text
Vec<String>
```

它只是 key。

Kubernetes 文档也明确说明 finalizer 本身通常并不指定需要运行的代码，只是一组键。

这意味着：

```text
资源类型
finalizer
负责 controller
允许状态
cleanup contract
```

之间主要靠 runtime convention 连接。

Setpoint 可以尝试把它提升成资源生命周期接口，而不是 metadata string protocol。

例如概念上：

```text
Active<T>
   ↓ delete
Deleting<T>
   ↓ finalize
Finalized
```

但必须承认：

> **机制不是新的，新的只是希望把它收进更严格的核心模型。**

---

# 13. Kubernetes GC 也已经是一个复杂的 Ownership Graph

Kubernetes 会根据 ownerReferences 自动做级联删除，并支持：

```text
foreground deletion
background deletion
orphaning
blockOwnerDeletion
finalizer
```

资源在 foreground deletion 中会保持可见，直到 blocking dependents 被处理。

而且这套通用图模型本身已经产生了大量复杂度。

例如 Kubernetes 甚至还需要通过 API discovery 把 OwnerReference 的 `kind` 找到真正的 API resource；KEP-2336 专门提出给 OwnerReference 增加更精确的 `resource` 字段，以减少 discovery、网络故障和歧义问题。

这正好是 Setpoint 应该避免的一类历史复杂度：

```text
通用 object
+
通用 runtime reference
+
动态 kind discovery
```

如果 owner 是：

```text
ResourceId<Workload>
```

很多问题根本不存在。

---

# 14. Crossplane 是 Ownership 设计的重点参考对象

Crossplane 的 Composition 非常值得读。

它已经明确使用 controller reference 表达：

> composed resource 的生命周期绑定到 composite resource。

并依赖 Kubernetes GC 完成删除。

更重要的是，它的实际 GC 实现明确遵循一个非常值得 Setpoint 借用的安全规则：

> **只删除我们能够证明由自己控制的资源。**

如果一个 observed composed resource 的 controller owner 不是当前 composite，Crossplane 不会删除它，否则可能形成 confused deputy，导致 controller 被利用去删除并不属于自己的任意资源。

这是一个非常重要的实现原则。

### 直接拿来

```text
Never delete what you cannot prove you own.
```

未来 Setpoint 的：

```text
Owner<T>
```

不只是 GC convenience。

它还应该是：

```text
destructive authority
```

的证明。

---

# 15. Crossplane 的 Observe-Only 也验证了 Owner / Ref 分离的必要性

Crossplane 有专门的设计讨论：

```text
管理一个外部资源
```

与：

```text
只观察一个已存在资源
```

应该是不同语义。

在正常管理模式下，Crossplane 成为 source of truth；但 observe-only 模式明确不取得资源 ownership。

这和我们区分：

```text
Owned<T>
```

与：

```text
Ref<T>
```

的动机高度一致。

因此这里也不应该重新发明问题。

真正要验证的是：

> 能不能把这种区别直接做成 control plane 的普通类型关系，而不是不同 controller/config option 的约定。

---

# 16. Pulumi：Parent Tree 与 Lifecycle 已经很接近

Pulumi 的 Resource 本身也有：

```text
parent
```

一个 child 拥有一个 parent。

Parent/child 会形成层次结构，并影响 resource option inheritance 与 lifecycle；Pulumi 明确保证删除时 children 在 parent 之前删除。

因此：

```text
single parent resource tree
+
lifecycle propagation
```

也绝不是 Setpoint 的原创概念。

区别仍然在于：

Pulumi 是 Infrastructure as Code execution engine。

Setpoint 是持续运行的 reconciliation runtime。

但 Pulumi 对以下问题的处理非常值得参考：

```text
parent

child

protect

deletedWith

provider inheritance

rename/alias

resource identity
```

---

# 17. Terraform：Dependency Graph 与 Destroy Ordering

Terraform 更进一步证明：

> resource lifecycle 本来就是 graph problem。

它构造 dependency graph，并从配置引用、`depends_on`、provider 等推导边。

对于销毁操作，Terraform 必须根据依赖关系反转创建顺序；resource replacement 甚至需要把一个节点拆成 destroy/create 两个节点，因为 create 与 destroy 的拓扑顺序可能不同。

所以未来 Setpoint 出现：

```text
dependency
readiness dependency
lifecycle ownership
```

时，不应该把所有 edge 都塞进一个“资源图”。

至少要认真区分：

```text
Ownership Edge

Reference Edge

Scheduling/Readiness Edge
```

它们具有完全不同的传播语义。

---

# 18. Distributed GC 文献不是我们真正要解决的问题

确实存在几十年的 distributed garbage collection 研究，例如 distributed reference counting。

它们研究的是：

```text
分布式内存/对象
跨节点 reference
如何发现 unreachable object
```

以及怎样减少 reference counting 的通信成本。

Setpoint 的问题其实简单得多：

```text
资源都注册在 control plane
owner edge 是显式的
删除是明确操作
```

所以我们不需要发明通用 distributed GC algorithm。

更准确的说法应该是：

> **Setpoint 做的是 persistent resource lifecycle management，而不是一般意义的 distributed garbage collection。**

GC 只是最终表现。

---

# 19. 第二轮之后最重要的思想修正

原来可能会说：

> Setpoint 的创新是 Rust ownership 用于分布式资源。

这个说法太大，也不准确。

现在应该改成：

> **Setpoint 想实验：如果把已有系统里分散存在的 controller ownership、resource parent、reference、finalization 和 reconciliation 收束成一个更严格的 typed lifecycle model，能够删掉多少运行时约定？**

这才是我们真正要做的。

---

# 20. Setpoint 当前不再声称什么

经过两轮调查，以下全部从“可能的创新”降级为“直接学习已有系统”：

```text
Desired State

Observed State

Reconciliation

Plan

Scheduler

Evaluation

GitOps

Source abstraction

Revision

Self-Healing

Prune

Rollback

Parent / Child

Single primary controller

Finalizer

Cascading GC

Resource Dependency Graph

CUE-based application declaration
```

如果这些东西我们重新设计了，也只是工程取舍。

不是发明。

---

# 21. Setpoint 现在真正要验证的假设

项目核心可以收缩成一个非常具体的问题：

> **如果资源从一开始就是强类型的，并且每个资源最多只有一个生命周期 Owner，其他关系全部是显式 Ref；同时删除被定义为持久化、可恢复的生命周期状态转换，那么 reconciliation control plane 是否可以显著减少 Kubernetes 式 generic object / ownerReference / finalizer / patch / SSA / workflow 机制？**

也就是：

```text
Typed Resource

        +

Owner<T>
Ref<T>

        +

DesiredRevision

        +

Reconcile

        +

Persistent Finalization
```

而不是：

```text
Generic Object
+
Metadata Conventions
+
Patch
+
OwnerReference[]
+
Finalizer[]
+
SSA
+
External GitOps Controller
```

---

# 22. 当前最重要的三条关系

以后 Setpoint 的 resource graph 至少必须明确区分三种 edge。

## Ownership

```text
A owns B
```

语义：

```text
B 的生命周期依赖 A

A 删除
→ B 必须删除
```

约束：

```text
每个 B 最多一个 owner
```

---

## Reference

```text
A refs B
```

语义：

```text
A 使用/依赖 B

A 删除
≠
B 删除
```

不影响 B 生命周期。

---

## Dependency

```text
A requires B.Ready
```

语义：

```text
A 的 reconciliation 依赖 B 满足某条件
```

影响：

```text
何时可以收敛
```

但不决定：

```text
谁拥有谁
```

这三类关系不能混在一起。

---

# 23. 下一阶段应该摸哪些石头过河

Setpoint 不应该再凭空设计完整平台。

优先沿着已经成熟的系统一点一点走。

---

## 石头一：Nomad 的 Evaluation → Plan

直接研究：

```text
Job
Node
Allocation
Evaluation
Plan
```

重点问题：

```text
为什么 Evaluation 是独立持久对象？

怎样做到 at-least-once reconciliation？

blocked evaluation 为什么存在？

plan optimistic concurrency 怎么处理？

scheduler 与 state mutation 如何解耦？
```

Setpoint 的：

```text
Reconcile → Plan
```

优先借这里。

---

## 石头二：Kubernetes Controller Runtime

重点研究：

```text
work queue

watch

requeue

resourceVersion

optimistic concurrency

SetControllerReference

finalizer

GC
```

不要因为想摆脱 Kubernetes 就不读 Kubernetes。

恰恰应该：

> 把它踩过的坑全部拿来。

尤其研究：

```text
owner reference update race

GC race

finalizer stuck

lost watch event

controller restart

idempotent reconcile
```

Kubernetes GC 代码现在甚至使用 resourceVersion precondition 防止删除时 ownerReferences 已经发生变化的竞态。

这些都是 Setpoint 一定会遇到的问题。

---

## 石头三：Crossplane Composition

重点读：

```text
composition reconciliation

desired composed resources

observed composed resources

resource ownership verification

observe-only resources

orphan/adoption

safe deletion
```

尤其把：

> 不删除无法证明属于自己的资源

变成 Setpoint 的基础安全规则。

---

## 石头四：Flux Source Controller

直接参考：

```text
Source abstraction

revision

fetch

auth

artifact identity

change notification
```

Source 层没有必要自己探索太多新理论。

---

## 石头五：Pulumi / Terraform

学习 resource graph 的：

```text
parent

dependency

protect

replacement

destroy ordering

identity migration
```

尤其提醒自己：

> ownership graph 和 dependency graph 不是一回事。

---

## 石头六：Orca

看现实工程。

重点不是理论，而是：

```text
怎样最少代码跑起来

control plane / agent 边界

runtime abstraction

small-cluster scheduler

state persistence

Raft

部署体验
```

Orca 目前大约 8 个 Rust crates、约 2.8 万行代码，已经有完整 control plane + agent 架构，是很好的工程量级参考。

---

## 石头七：Rūsternetes

专门用来观察：

> Kubernetes compatibility 的代价。

如果某个机制在 Rūsternetes 里已经需要：

```text
大量 controller

大量 API handlers

大量特殊逻辑

大量 conformance tests
```

就应该反问：

> Setpoint 真有必要继承吗？

---

## 石头八：KubeVela

学习：

```text
CUE 怎样真正进入 production control plane
```

但同时观察：

```text
programmability
→ workflow
→ addon
→ platform
```

这条扩张路径。

Setpoint 要知道自己在哪一步停。

---

# 24. 第一阶段真正应该实现什么

不要先做：

```text
scheduler

containerd

network

service discovery

GitHub webhook

UI
```

先验证最核心的 resource runtime。

第一阶段甚至可以全部在内存里。

---

## Phase 1：Typed Resource Store

只有：

```text
ResourceId<T>

Resource<T>

Desired<T>

Observed<T>

Revision
```

实现：

```text
create

read

compare-and-swap update

watch
```

---

## Phase 2：Ownership

加入：

```text
Owner<T>

Ref<T>
```

必须证明：

```text
一个资源最多一个 Owner

Owner 必须存在

Ownership 不形成 cycle

Ref 不参与生命周期

Owner transfer 必须原子
```

---

## Phase 3：Lifecycle

资源生命周期：

```text
Active
  ↓
Deleting
  ↓
Deleted
```

删除必须：

```text
persistent

retryable

idempotent

crash recoverable
```

这里验证我们所谓：

```text
Persistent Async Drop
```

到底有没有真正减少 Finalizer 类复杂度。

---

## Phase 4：Ownership GC

构造：

```text
Application
  ↓ owns
Workload
  ↓ owns
Instance
```

然后随机在任意步骤：

```text
kill controller
restart
重复事件
丢 watch
冲突 update
```

最终仍必须满足：

```text
整个 subtree 正确消失
```

这应该成为第一个真正重要的 property test。

---

## Phase 5：Reconcile

Fake Driver：

```text
Desired
  ↓
Reconciler
  ↓
Plan
  ↓
Fake Runtime
  ↓
Observed
```

验证：

```text
idempotency

eventual convergence

crash recovery

stale revision rejection
```

---

## Phase 6：Source

再增加：

```text
LocalSource

GitSource

DesiredRevision
```

这时候 GitOps 才进入系统。

Source 修改：

```text
Revision A → Revision B
```

应该只是 normal reconciliation input。

---

## Phase 7：真正 Runtime

最后才接：

```text
containerd
```

此时我们已经知道：

> resource model 本身是否值得继续。

如果核心模型不好，没有必要先花几个月写 scheduler 和网络。

---

# 25. 最值得做的测试不是 feature test

第一批测试应该围绕 invariant。

例如：

```text
owner 不存在 → create child 必须失败

第二个 owner → 必须失败

owner transfer 与 delete 并发 → 不能产生 orphan

删除中 crash → restart 后继续 finalize

finalize 执行两次 → 结果一致

watch event 丢失 → periodic reconcile 最终恢复

CAS conflict → 不能静默覆盖新状态

Ref target 删除 → reference holder 不获得 ownership

Source 回滚 → 正常产生旧 DesiredRevision

任意操作序列后 ownership graph 仍为 forest
```

这些比：

```text
能不能部署 nginx
```

重要得多。

nginx 很容易。

生命周期正确性才是这个项目真正值得实验的部分。

---

# 26. 关于“Setpoint”这个名字

搜索过程中发现：

```text
Setpoint-dev/Setpoint
```

已经是一个活跃的 Rust 项目。

它拥有约 5.6k GitHub stars，而且其核心组件明确包括：

```text
Rust orchestration engine

actor orchestrator

durable execution engine

multi-region KV
```

因此 `Setpoint` 作为公开项目名冲突太强。

当前文档仍暂时使用：

```text
Setpoint
```

作为内部代号。

但正式建仓库前应该换名。

这是下一篇 Diary 可以处理的问题，不影响当前架构讨论。

---

# 27. 两轮搜索之后的项目定位

现在已经不应该描述成：

> Rust 重写 Kubernetes。

也不应该描述成：

> 一个轻量 Kubernetes。

更不应该描述成：

> Kubernetes + Argo CD 的 Rust 一体化版本。

更准确的是：

> **一个实验性的 typed desired-state runtime，研究能否通过更严格的资源、所有权和生命周期模型，简化传统 reconciliation orchestrator 的控制面。**

它首先是：

```text
Resource Runtime
```

其次才是：

```text
Container Orchestrator
```

---

# 28. 当前实现哲学

经过两轮调查，Setpoint 的实现哲学可以暂时压缩成：

```text
问题模型优先于历史实现

成熟理论直接拿

成熟失败经验直接拿

Typed Resource 优先于 Generic Object

Ownership 与 Reference 必须分离

Ownership 与 Dependency 必须分离

生命周期必须持久化

删除必须幂等并可恢复

只删除能够证明自己拥有的资源

Source 只产生 DesiredRevision

GitOps 不成为第二套 Reconciliation

Plan 优先于直接副作用

Invariant 优先于 Feature

兼容不是默认目标

历史格式优先 import，不进入 runtime

能少一个机制，就不要发明一个机制
```

其中最重要的原则仍然是：

> **继承已经证明正确的问题模型，拒绝继承为历史兼容产生的大量具体机制。**

但现在还需要补上一句：

> **继承以前先搜索；看起来很漂亮的抽象，也很可能已经有人踩过十年的坑。**

---

# 29. 当前参考地图

后续开发时遇到问题，可以优先按照这张表找答案：

| 问题 | 第一参考对象 |
|---|---|
| Reconciliation / Evaluation | Nomad |
| Scheduler / Plan | Nomad |
| Watch / Work Queue | Kubernetes |
| Revision / CAS | Kubernetes / Nomad |
| Owner / GC | Kubernetes |
| Finalization | Kubernetes |
| Composition | Crossplane |
| Safe destructive ownership | Crossplane |
| Observe without owning | Crossplane |
| Source / Git revision | Flux |
| CUE in control plane | KubeVela |
| Parent/child lifecycle | Pulumi |
| Dependency / destroy graph | Terraform |
| 小型 Rust orchestrator 工程 | Orca |
| Kubernetes compatibility 成本 | Rūsternetes |
| Reactor-style resource runtime | Meta Orchestrator |

Setpoint 的任务不是赢过这些系统的每一个部分。

而是：

> **把它们已经证明正确的部分拿过来，看能否用一个更小、更强约束的核心模型重新拼起来。**

这就是下一阶段要摸着过河的石头。