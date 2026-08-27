# Setpoint Diary 0001：项目动机与核心模型

## 1. Setpoint 是什么

Setpoint 是一个以 Rust 实现的分布式资源协调与编排框架。

它继承 Kubernetes 最核心的思想：

> 用户描述期望状态，系统持续观察实际状态，并通过 reconciliation 使两者最终收敛。

Setpoint 并不以兼容 Kubernetes 为目标，也不准备重新实现完整的 Kubernetes API、生态和历史行为。

它更接近一次重新设计：

> 如果已经知道 Kubernetes 十余年实践中哪些抽象真正重要，又不需要承担既有生态兼容成本，那么一个新的 reconciliation system 最少需要什么？

Setpoint 希望保留这些已经被实践证明有效的部分，同时重新审视 Kubernetes 因历史演进、兼容性和通用性而积累的复杂度。

---

## 2. Setpoint 源于什么

Setpoint 直接源于 Kubernetes。

Kubernetes 最值得保留的部分并不是 YAML，也不是某个具体 API，而是围绕资源状态形成的一套控制模型：

```text
Desired State
      │
      ▼
   Observe
      │
      ▼
 Reconcile
      │
      ▼
    Plan
      │
      ▼
   Execute
      │
      ▼
Observed State
      │
      └───────────↺
```

用户不直接描述：

```text
创建容器 A
等待 A
创建容器 B
```

而是描述：

```text
Workload A
replicas = 3
```

系统自行处理：

```text
当前 2 个实例
→ 创建 1 个

当前 4 个实例
→ 删除 1 个

某个实例死亡
→ 创建替代实例
```

这种以状态收敛而不是命令执行为中心的模型，是 Setpoint 最明确要继承的东西。

---

## 3. Setpoint 不准备继承什么

Setpoint 不以 Kubernetes API compatibility 为目标。

因此第一阶段明确不承担以下历史负担：

```text
YAML 作为核心数据模型

通用 unstructured object

任意 actor PATCH 任意字段

多套 PATCH 语义

Server-Side Apply

managedFields

大量历史 apiVersion

annotation 驱动正式行为

admission webhook 链

CRD conversion webhook

围绕 JSON/OpenAPI 恢复类型信息的运行时机制

为旧客户端、旧 controller、旧 API 保留兼容行为
```

这些机制中的很多都在解决真实问题。

Setpoint 并不否认问题本身。

Setpoint 想重新设计的是：

> 是否可以通过更严格的资源模型、所有权模型和类型边界，在更底层消除一部分问题，而不是继续为一个高度开放的 Object/PATCH 模型增加补丁。

---

## 4. Setpoint 想改进什么

### 4.1 强类型资源

Setpoint 不希望内部核心对象退化成：

```text
kind: String
spec: Map<String, Value>
status: Map<String, Value>
```

而希望资源从进入系统开始就是具体类型：

```rust
Resource<WorkloadSpec, WorkloadStatus>
```

不同资源之间拥有明确的结构和合法状态。

---

### 4.2 Desired 与 Observed 分离

Kubernetes 使用：

```text
spec
status
```

表达期望与观察状态。

这个思想保留，但 Setpoint 倾向于让二者在模型上更加明确：

```text
Desired<T>
Observed<T>
```

它们不是同一个对象中两个约定俗成的字段，而是两个职责不同的数据域。

---

### 4.3 单一生命周期 Owner

Setpoint 借鉴 Rust ownership 的核心原则：

> 一个资源最多拥有一个生命周期 owner。

例如：

```text
Application
    owns
      ↓
Workload
    owns
      ↓
Instance
```

如果多个资源共享另一个资源：

```text
Service ──ref──▶ Secret
Workload ─ref──▶ Secret
```

这种关系不是 ownership，而只是 reference。

因此：

```text
Owned<T>
Ref<T>
```

必须是两种不同的关系。

Setpoint 不准备支持模糊的“多个生命周期 owner”。

---

### 4.4 Persistent Async Drop

Rust 中：

```text
value 离开生命周期
→ Drop
→ cleanup
```

分布式系统无法立即完成删除。

因此 Setpoint 将删除理解为：

> 持久化、可恢复、异步的 Drop。

资源进入：

```text
Deleting
```

状态后，其清理过程允许：

```text
失败
重试
controller 重启
node 掉线
外部 API 暂时不可用
```

只有清理完成后，资源本身才真正消失。

这对应 Kubernetes Finalizer 解决的问题，但希望用一个更统一的生命周期模型表达。

---

### 4.5 Ownership 驱动 GC

如果：

```text
Application
└── Workload
    ├── Instance A
    └── Instance B
```

删除 Application 时：

```text
Application
↓
Workload
↓
Instances
```

应该由统一的 ownership runtime 负责，而不是让每个 controller 手写自己的级联删除逻辑。

生命周期图应尽量保持为森林：

```text
每个节点最多一个 owner
ownership 不允许 cycle
```

从而使 GC 成为简单、可预测的基础设施能力。

---

### 4.6 Controller 只维护 invariant

Controller 不应该知道整个系统。

一个 controller 只负责一个局部关系：

```text
Desired
+
Observed
↓
Plan
```

概念接口：

```rust
trait Controller {
    type Desired;
    type Observed;

    async fn reconcile(
        &self,
        desired: &Self::Desired,
        observed: &Self::Observed,
    ) -> Plan;
}
```

Controller 的职责不是“执行完整业务流程”。

它只维护自己的 invariant。

---

## 5. 当前核心抽象

Setpoint 第一阶段准备围绕以下几个机械概念构建：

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

### Resource

系统中拥有稳定身份和生命周期的对象。

```text
Resource<T>
```

---

### Desired

用户或上层 controller 希望资源达到的状态。

```text
Desired<T>
```

---

### Observed

系统当前确认的实际状态。

```text
Observed<T>
```

---

### Revision

用于乐观并发控制。

```text
read revision N
modify
write if revision == N
```

否则产生 conflict。

---

### Owner

生命周期关系。

```text
Owner<A, B>
```

表示：

```text
A owns B
```

A 被删除时，B 必须进入删除流程。

---

### Ref

非生命周期引用。

```text
Ref<T>
```

引用消失不会导致目标资源被删除。

---

### Watch

状态变化通知。

Watch 只用于提高响应速度，而不是正确性的唯一来源。

即：

```text
event-driven reconciliation
+
periodic recovery
```

丢失事件不能破坏最终收敛。

---

### Reconcile

核心状态转换：

```text
Desired + Observed → Plan
```

---

### Plan

Controller 计算出的待执行操作。

第一阶段希望尽量保持为显式数据，而不是 controller 内部直接产生大量副作用。

---

### Finalize

资源删除前必须完成的异步清理。

要求：

```text
idempotent
retryable
persistent
```

---

### Driver

Setpoint 与外部系统的边界。

例如：

```text
RuntimeDriver
NetworkDriver
StorageDriver
```

Setpoint 不准备重新实现 container runtime、网络和存储系统。

---

## 6. 第一阶段资源模型

第一版不追求完整编排能力。

暂定只有：

```text
Application
    │
    owns
    ▼
Workload
    │
    owns
    ▼
Instance
```

其中：

```text
Application
```

表示一组具有共同生命周期的资源。

```text
Workload
```

表示某类希望持续存在的工作负载及其副本要求。

```text
Instance
```

表示实际运行单元。

第一阶段甚至可以使用 Fake Runtime，而不是立即连接 containerd。

目标首先是验证状态模型，而不是运行真实生产 workload。

---

## 7. 第一阶段必须证明的性质

Setpoint 最初的成功标准不是“可以替代 Kubernetes”。

而是证明以下几个基础性质：

### 收敛

```text
Desired != Observed
```

时系统能够最终达到：

```text
Desired == Observed
```

前提是外部环境允许。

### Crash Recovery

Controller 在任意 reconciliation 中间退出并重启后，系统仍然能够继续收敛。

### Idempotency

同一个 reconciliation 被执行多次不会破坏系统状态。

### Ownership

删除 owner 后，其 owned subtree 最终全部完成删除。

### Reference Safety

删除引用者不会错误删除被引用资源。

### Finalization

外部清理失败时资源保持 Deleting，并能够在恢复后继续完成。

### Concurrency

Revision/CAS 能阻止静默覆盖其他 controller 的并发修改。

---

## 8. 当前非目标

第一阶段明确不做：

```text
Kubernetes API compatibility

完整 scheduler

复杂网络模型

CSI

Ingress/Gateway

autoscaling

multi-cloud

admission ecosystem

operator marketplace

Helm compatibility

kubectl compatibility

完整 RBAC

完整 HA control plane
```

需要时再增加。

---

## 9. 与 CueFlow 的关系

Setpoint 不依赖 CueFlow 才能成立。

初期可以使用：

```text
in-process call
HTTP/JSON
simple channel
```

完成开发。

未来自然的第一个集成点是：

```text
Setpoint Control Plane
        ↕
     CueFlow
        ↕
Setpoint Node Agent
```

如果 CueFlow 到那时尚未成熟，Setpoint 仍然继续开发。

两个项目保持独立。

---

## 10. 当前原则

Setpoint 暂时遵循以下原则：

```text
状态优先于命令

收敛优先于流程

单一 owner 优先于任意 ownership graph

显式 reference 优先于隐式共享

类型优先于 Map<String, Value>

恢复能力优先于事件可靠性假设

幂等优先于 exactly-once 幻觉

简单的基础原语优先于大量特殊机制

先证明模型，再增加生态
```

Setpoint 不试图重新实现 Kubernetes。

它希望回答的是一个更小的问题：

> 如果从今天重新设计一个 reconciliation runtime，我们真正需要留下什么？