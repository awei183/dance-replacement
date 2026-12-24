import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Check, CircleAlert, Clock3, Film, Image as ImageIcon, LoaderCircle, RefreshCw, Sparkles } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader } from "@/components/ui/card";
import { UploadField } from "@/components/UploadField";
import "./index.css";

type Task = { id: string; status: string; created_at: number; message: string };

const statusText: Record<string, string> = {
  submitted: "已提交",
  running: "处理中",
  success: "已完成",
  succeeded: "已完成",
  failed: "失败",
};

function App() {
  const [video, setVideo] = useState<File | null>(null);
  const [image, setImage] = useState<File | null>(null);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [configured, setConfigured] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function refresh() {
    try {
      const [health, taskResponse] = await Promise.all([
        fetch("/api/health").then((response) => response.json()),
        fetch("/api/tasks"),
      ]);
      const taskList: Task[] = await taskResponse.json();
      const activeTasks = await Promise.all(
        taskList.map(async (task) => {
          if (!["submitted", "running", "pending"].includes(task.status)) return task;
          const response = await fetch(`/api/tasks/${encodeURIComponent(task.id)}`);
          return response.ok ? (await response.json() as Task) : task;
        }),
      );
      setConfigured(health.configured);
      setTasks(activeTasks);
    } catch {
      setError("无法连接到后台服务");
    }
  }

  useEffect(() => {
    refresh();
    const timer = window.setInterval(refresh, 12000);
    return () => window.clearInterval(timer);
  }, []);

  async function submit(event: React.FormEvent) {
    event.preventDefault();
    if (!video || !image) {
      setError("请选择原视频和人物参考图");
      return;
    }
    setBusy(true);
    setError("");
    try {
      const body = new FormData();
      body.append("video", video);
      body.append("image", image);
      const response = await fetch("/api/tasks", { method: "POST", body });
      const payload = await response.json();
      if (!response.ok) throw new Error(payload.error ?? "提交失败");
      setVideo(null);
      setImage(null);
      await refresh();
    } catch (submitError) {
      setError(submitError instanceof Error ? submitError.message : "提交失败");
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="app-shell">
      <header className="topbar">
        <a className="brand" href="/">
          <span className="brand-mark">DR</span>
          <span><strong>Dance Replacement</strong><small>舞台控制台</small></span>
        </a>
        <div className={`service-state ${configured ? "service-ready" : ""}`}>
          <i />{configured ? "服务已就绪" : "等待运行配置"}
        </div>
      </header>

      <section className="intro">
        <div>
          <p className="eyebrow">人物替换工作流</p>
          <h1>把镜头交给<br /><em>另一个人。</em></h1>
          <p className="intro-copy">上传两个素材，提交一次替换。云端处理进度会在这里持续更新。</p>
        </div>
        <div className="intro-mark"><Sparkles size={19} /><span>01</span></div>
      </section>

      <div className="content-grid">
        <Card>
          <CardHeader>
            <div><p className="section-label">新任务</p><h2>准备一次替换</h2></div>
            <Badge>2 个文件</Badge>
          </CardHeader>
          <CardContent>
            <form onSubmit={submit}>
              <div className="upload-grid">
                <UploadField label="原视频" hint="MP4 / MOV，展示动作的主镜头" accept="video/*" file={video} onChange={setVideo} />
                <UploadField label="人物参考图" hint="正面、光线均匀的半身或全身图" accept="image/*" file={image} onChange={setImage} accent />
              </div>
              <div className="submit-row">
                <p><span className="cost-dot" />任务会产生 RunningHub 消费</p>
                <Button type="submit" disabled={busy}>
                  {busy ? <LoaderCircle className="spin" size={16} /> : "开始替换"}
                </Button>
              </div>
              {error && <p className="error-message"><CircleAlert size={15} />{error}</p>}
            </form>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <div><p className="section-label">任务轨迹</p><h2>最近的镜头</h2></div>
            <Button variant="ghost" size="icon" onClick={refresh} aria-label="刷新任务"><RefreshCw size={17} /></Button>
          </CardHeader>
          <CardContent>
            {tasks.length === 0 ? (
              <div className="empty-state"><Clock3 size={24} /><p>还没有任务<br /><small>下一次提交会出现在这里</small></p></div>
            ) : (
              <div className="task-list">
                {tasks.map((task) => (
                  <article className="task" key={task.id}>
                    <div className="task-top"><strong>任务 {task.id.slice(0, 8)}</strong><Badge><Check size={12} />{statusText[task.status] ?? task.status}</Badge></div>
                    <p>{task.message}</p><small>{new Date(task.created_at * 1000).toLocaleString("zh-CN")}</small>
                  </article>
                ))}
              </div>
            )}
          </CardContent>
        </Card>
      </div>
      <footer><span><Film size={13} /> 本地服务</span><span><ImageIcon size={13} /> RunningHub / SCAIL-2</span></footer>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(<StrictMode><App /></StrictMode>);
