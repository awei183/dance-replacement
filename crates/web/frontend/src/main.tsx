import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { HashRouter, NavLink, Route, Routes, useLocation } from "react-router-dom";
import {
  Check,
  CircleAlert,
  Clock3,
  LayoutDashboard,
  LoaderCircle,
  Monitor,
  Moon,
  Plus,
  RefreshCw,
  Settings2,
  Sun,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Separator } from "@/components/ui/separator";
import { Textarea } from "@/components/ui/textarea";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { UploadField } from "@/components/UploadField";
import "./index.css";

type Task = { id: string; status: string; created_at: number; message: string };
type AppRecord = { id: string; name: string; remote_id: string; description: string; active: boolean; parameters: { name: string; parameter_type: string; required: boolean }[] };
type Theme = "system" | "light" | "dark";

const statusText: Record<string, string> = {
  submitted: "已提交",
  running: "处理中",
  success: "已完成",
  succeeded: "已完成",
  failed: "失败",
};

function useTheme() {
  const [theme, setTheme] = useState<Theme>(() => {
    const saved = window.localStorage.getItem("dance-replacement-theme");
    return saved === "light" || saved === "dark" ? saved : "system";
  });

  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const applyTheme = () => {
      const resolved = theme === "system" ? (media.matches ? "dark" : "light") : theme;
      document.documentElement.dataset.theme = resolved;
      document.documentElement.style.colorScheme = resolved;
    };
    applyTheme();
    window.localStorage.setItem("dance-replacement-theme", theme);
    if (theme === "system") media.addEventListener("change", applyTheme);
    return () => media.removeEventListener("change", applyTheme);
  }, [theme]);

  return [theme, setTheme] as const;
}

function Shell({ children }: { children: React.ReactNode }) {
  const location = useLocation();
  const [theme, setTheme] = useTheme();
  const items = [
    { to: "/", label: "工作台", icon: LayoutDashboard, end: true },
    { to: "/apps", label: "应用管理", icon: Settings2 },
  ];
  return (
    <div className="console-shell">
      <header className="top-nav">
        <a className="brand" href="#/">
          <span className="brand-mark">DR</span>
          <span><strong>Dance Replacement</strong><small>视频人物替换控制台</small></span>
        </a>
        <Separator />
        <nav className="menu" aria-label="主菜单">
          {items.map(({ to, label, icon: Icon, end }) => <NavLink key={to} to={to} end={end} className={({ isActive }) => `menu-link ${isActive ? "menu-link-active" : ""}`}><Icon data-icon="inline-start" />{label}</NavLink>)}
        </nav>
        <div className="nav-actions">
          <span className="nav-context"><span className="service-dot" />{location.pathname === "/apps" ? "应用配置" : "本地服务"}</span>
          <ToggleGroup
            className="theme-toggle"
            type="single"
            value={theme}
            onValueChange={(value) => value && setTheme(value as Theme)}
            aria-label="界面主题"
          >
            <ToggleGroupItem value="system" aria-label="跟随系统" title="跟随系统"><Monitor /></ToggleGroupItem>
            <ToggleGroupItem value="light" aria-label="浅色主题" title="浅色主题"><Sun /></ToggleGroupItem>
            <ToggleGroupItem value="dark" aria-label="深色主题" title="深色主题"><Moon /></ToggleGroupItem>
          </ToggleGroup>
        </div>
      </header>
      <main className="main-area">{children}</main>
    </div>
  );
}

function Workspace() {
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
    <div className="page-shell">
      <header className="page-header">
        <div>
          <p className="page-kicker">人物替换</p>
          <h1>创建替换任务</h1>
          <p className="page-description">上传动作视频与人物参考图，提交后在右侧查看处理进度。</p>
        </div>
        <div className={`service-state ${configured ? "service-ready" : ""}`}>
          <i />{configured ? "服务已就绪" : "等待运行配置"}
        </div>
      </header>

      <div className="content-grid">
        <Card className="workspace-card">
          <CardHeader>
            <div>
              <CardTitle>上传任务素材</CardTitle>
              <CardDescription>两个素材会作为同一次人物替换任务提交。</CardDescription>
            </div>
            <Badge>需要 2 个文件</Badge>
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
                  {busy && <LoaderCircle className="spin" data-icon="inline-start" />}
                  {busy ? "正在提交" : "开始替换"}
                </Button>
              </div>
              {error && <p className="error-message"><CircleAlert size={15} />{error}</p>}
            </form>
          </CardContent>
        </Card>

        <Card className="activity-card">
          <CardHeader>
            <div>
              <CardTitle>最近任务</CardTitle>
              <CardDescription>RunningHub 返回的实时处理状态。</CardDescription>
            </div>
            <Button variant="ghost" size="icon" onClick={refresh} aria-label="刷新任务"><RefreshCw /></Button>
          </CardHeader>
          <CardContent>
            {tasks.length === 0 ? (
              <div className="empty-state"><Clock3 /><p>暂无任务<small>提交后的任务会显示在这里</small></p></div>
            ) : (
              <div className="task-list">
                {tasks.map((task) => (
                  <article className="task" key={task.id}>
                    <div className="task-top"><strong>任务 {task.id.slice(0, 8)}</strong><Badge><Check />{statusText[task.status] ?? task.status}</Badge></div>
                    <p>{task.message}</p><small>{new Date(task.created_at * 1000).toLocaleString("zh-CN")}</small>
                  </article>
                ))}
              </div>
            )}
          </CardContent>
        </Card>
      </div>
      <footer><span>本地控制台</span><span>任务由 RunningHub 处理</span></footer>
    </div>
  );
}

function AppsPage() {
  const [apps, setApps] = useState<AppRecord[]>([]);
  const [open, setOpen] = useState(false);
  const [url, setUrl] = useState("");
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");

  async function refreshApps() {
    const response = await fetch("/api/apps");
    if (!response.ok) throw new Error("无法加载应用列表");
    setApps(await response.json());
  }
  useEffect(() => { refreshApps().catch((e) => setError(e.message)); }, []);
  async function addApp(event: React.FormEvent) {
    event.preventDefault(); setBusy(true); setError(""); setNotice("");
    try {
      const response = await fetch("/api/apps", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ url, name: name || undefined, description: description || undefined }) });
      const payload = await response.json();
      if (!response.ok) throw new Error(payload.error ?? "应用导入失败");
      setApps((current) => [...current.filter((app) => app.id !== payload.id), payload]);
      setOpen(false); setUrl(""); setName(""); setDescription(""); setNotice("应用已添加，远程节点参数已同步");
    } catch (e) { setError(e instanceof Error ? e.message : "应用导入失败"); } finally { setBusy(false); }
  }
  return (
    <div className="page-shell">
      <header className="page-header">
        <div>
          <p className="page-kicker">RunningHub</p>
          <h1>应用管理</h1>
          <p className="page-description">导入 AI 应用并同步可配置的远程节点。</p>
        </div>
        <Dialog open={open} onOpenChange={setOpen}>
          <DialogTrigger asChild><Button><Plus data-icon="inline-start" />添加应用</Button></DialogTrigger>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>添加 RunningHub 应用</DialogTitle>
              <DialogDescription>粘贴 AI 应用链接，系统会读取远程节点并保存到本地注册库。</DialogDescription>
            </DialogHeader>
            <form className="dialog-form" onSubmit={addApp}>
              <div className="field"><Label htmlFor="app-url">应用链接</Label><Input id="app-url" placeholder="https://www.runninghub.cn/ai-detail/..." value={url} onChange={(e) => setUrl(e.target.value)} required /></div>
              <div className="field"><Label htmlFor="app-name">本地名称 <span>可选</span></Label><Input id="app-name" placeholder="例如：舞蹈人物替换" value={name} onChange={(e) => setName(e.target.value)} /></div>
              <div className="field"><Label htmlFor="app-description">说明 <span>可选</span></Label><Textarea id="app-description" placeholder="记录这个应用的用途或素材要求" value={description} onChange={(e) => setDescription(e.target.value)} /></div>
              <DialogFooter><Button type="submit" disabled={busy}>{busy && <LoaderCircle className="spin" data-icon="inline-start" />}导入并保存</Button></DialogFooter>
            </form>
          </DialogContent>
        </Dialog>
      </header>
      {notice && <p className="notice"><Check data-icon="inline-start" />{notice}</p>}
      {error && <p className="error-message"><CircleAlert data-icon="inline-start" />{error}</p>}
      <section className="apps-grid">
        {apps.length === 0 ? (
          <Card className="empty-card"><CardContent><div className="empty-state"><Settings2 /><p>暂无应用<small>添加一个 RunningHub AI 应用开始配置</small></p></div></CardContent></Card>
        ) : apps.map((app) => (
          <Card key={app.id}>
            <CardHeader>
              <div><CardTitle>{app.name}</CardTitle><CardDescription>{app.description || "尚未填写应用说明"}</CardDescription></div>
              <Badge>{app.active ? "已启用" : "已停用"}</Badge>
            </CardHeader>
            <CardFooter>
              <span>远程 ID <strong>{app.remote_id}</strong></span>
              <span>{app.parameters.length} 个参数</span>
            </CardFooter>
          </Card>
        ))}
      </section>
    </div>
  );
}

function App() {
  return <HashRouter><Shell><Routes><Route path="/" element={<Workspace />} /><Route path="/apps" element={<AppsPage />} /><Route path="*" element={<Workspace />} /></Routes></Shell></HashRouter>;
}

createRoot(document.getElementById("root")!).render(<StrictMode><App /></StrictMode>);
