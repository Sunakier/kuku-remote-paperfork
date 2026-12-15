import { useState, type ReactNode } from "react";
import { ArrowDownLeft, ArrowUpRight, Check, ChevronDown, Copy, Ellipsis, LoaderCircle, Monitor, Pencil, Radar, ShieldAlert, ShieldCheck, Trash2, X } from "lucide-react";
import { copyTextSafe, remoteApi } from "../api/remote";
import {
  dedupeBookmarks,
  extractBookmarkPeerCode,
  formatBookmarkAddressLabel,
} from "../types/remote";
import type { DesktopSplitHomeProps } from "./DesktopSplitHome";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";

type PanelProps = {
  model: DesktopSplitHomeProps;
  peers: DesktopSplitHomeProps["discovered"];
  form: ReactNode;
  side: string;
  changeSide: (value: string) => void;
  editRemark: (data: {deviceId: string; rawTitle: string; draft: string}) => void;
};

export function ConnectionPanel({ model, peers, form, side, changeSide, editRemark }: PanelProps) {
  const {
    t, scanning, onScanLan, onSaveDeviceName, agentHostStatus, account, privateCloud,
    onUpdateHostPreferences, onToggleLocalHosting, onOpenSettings, onShowToast,
    onRemoveBookmark, onConnectAddr, onConnectAssistInput, bookmarks, deviceMetaMap, connecting,
    desktopPermissions, onRequestCapturePerm, onOpenA11yWizard,
  } = model;
  const [editingSelfName, setEditingSelfName] = useState(false);
  const [selfNameDraft, setSelfNameDraft] = useState("");
  const localPeerCodeRaw = privateCloud?.peer_code || "";
  const formattedLocalPeerCode = localPeerCodeRaw
    ? localPeerCodeRaw.replace(/(\d{3})(?=\d)/g, "$1 ")
    : "— — —";
  const passwordSet = agentHostStatus?.has_custom_password ?? agentHostStatus?.has_static_pin;
  const hostName = agentHostStatus?.host_name || account?.display_name || "—";
  const hostAvailable = Boolean(agentHostStatus?.supported);
  const listening = agentHostStatus?.listening;
  const visibleBookmarks = dedupeBookmarks(bookmarks).filter(
    (bm) => !peers.some((p) => p.beacon.host_id === bm.host_id)
  );
  const hasDevices = peers.length + visibleBookmarks.length > 0;

  function peerRow(deviceId: string, rawTitle: string, addr: string, protectedPeer: boolean,
    connect: (display: string) => void, remove?: (display: string) => void) {
    const remark = deviceMetaMap[deviceId]?.remark?.trim();
    const name = remark || rawTitle;
    return <div key={deviceId + ":" + addr} className="flex items-center gap-3 border-b py-3 last:border-b-0">
      <Monitor aria-hidden className="size-4 shrink-0 text-muted-foreground" />
      <div className="min-w-0 flex-1">
        <div className="truncate font-medium">{name}</div>
        <div className="truncate text-xs text-muted-foreground">{addr}{protectedPeer && " · " + t("proHome.assistFavHasPin")}</div>
      </div>
      <Button type="button" size="sm" variant="outline" disabled={connecting} onClick={() => connect(name)}>
        {t("desk.connectNow")}
      </Button>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button type="button" variant="ghost" size="icon-sm" aria-label={t("desk.hiddenMenu",{device:name})}><Ellipsis /></Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem onSelect={() => editRemark({ deviceId, rawTitle, draft: remark ?? "" })}>
            <Pencil />{t("bento.remarkBtn")}
          </DropdownMenuItem>
          {remove && <DropdownMenuItem variant="destructive" onSelect={() => remove(name)}>
            <Trash2 />{t("hosts.deleteAction")}
          </DropdownMenuItem>}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>;
  }

  function copyInvite() {
    const codeTxt = agentHostStatus?.dynamic_token
      ? " | " + t("proHome.assistDynCodeLabel") + ": " + agentHostStatus.dynamic_token
      : "";
    const shareTxt = t("proHome.assistLocalIdLabel") + ": " + (localPeerCodeRaw || agentHostStatus?.host_name || "") + codeTxt;
    if (!navigator.clipboard) return onShowToast(t("desk.copyFailed"));
    void navigator.clipboard.writeText(shareTxt).then(
      () => onShowToast(t("proHome.assistCopiedToast")),
      () => onShowToast(t("desk.copyFailed")),
    );
  }

  return <section className="ku-connection">
    <Tabs value={side} onValueChange={changeSide} className="gap-8">
      <TabsList className="grid h-11 w-full grid-cols-2 p-1" aria-label={t("desk.connectingPanel")}>
        <TabsTrigger value="send"><ArrowUpRight />{t("desk.send")}</TabsTrigger>
        <TabsTrigger value="receive"><ArrowDownLeft />{t("desk.receive")}
          {listening && <span className="size-1.5 rounded-full bg-emerald-600" role="img" aria-label={t("desk.allowState")} />}
        </TabsTrigger>
      </TabsList>
      <TabsContent value="send">
        {form}
        <Separator className="my-7" />
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-sm font-medium">{t("desk.nearby")}</h2>
            {!hasDevices && <p className="mt-1.5 text-[13px] text-muted-foreground">{t("desk.nearbyEmpty")}</p>}
          </div>
          <Button type="button" variant="outline" disabled={scanning} onClick={onScanLan}>
            {scanning ? <LoaderCircle className="animate-spin" /> : <Radar />}
            {scanning ? t("hosts.scanningBtn") : t("desk.findLocal")}
          </Button>
        </div>
        {hasDevices && <div className="mt-3">
          {peers.map(({beacon,addr}) => peerRow(beacon.host_id, beacon.host_name, addr, beacon.requires_pin,
            name => onConnectAddr(name, addr, beacon.requires_pin)))}
          {visibleBookmarks.map(bm => {
            const addrLabel = formatBookmarkAddressLabel(bm);
            const peerCode = extractBookmarkPeerCode(bm);
            return peerRow(
              bm.host_id,
              bm.host_name,
              addrLabel,
              Boolean(bm.security_pin),
              (name) => {
                if (peerCode && (bm.addr.startsWith("peer:") || !bm.addr.trim())) {
                  onConnectAssistInput(peerCode, bm.security_pin ?? "");
                } else {
                  onConnectAddr(name, bm.addr, false, bm.security_pin);
                }
              },
              onRemoveBookmark && (name => onRemoveBookmark(bm.host_id, bm.addr, name))
            );
          })}
        </div>}
      </TabsContent>
      <TabsContent value="receive">
        {onSaveDeviceName && <div className="mb-5">
          {editingSelfName ? (
            <form className="flex items-center gap-2" onSubmit={event => {
              event.preventDefault();
              onSaveDeviceName(selfNameDraft.trim() || null);
              setEditingSelfName(false);
            }}>
              <Input autoFocus aria-label={t("kuku.deviceNameLabel")} maxLength={48} value={selfNameDraft}
                placeholder={agentHostStatus?.host_name || t("kuku.deviceNamePlaceholder")}
                onChange={event => setSelfNameDraft(event.target.value)}
                onKeyDown={event => { if (event.key === "Escape") setEditingSelfName(false); }} />
              <Button type="submit" size="icon" aria-label={t("kuku.deviceNameSaveBtn")}><Check /></Button>
              <Button type="button" variant="outline" size="icon" aria-label={t("bento.cancelBtn")} onClick={() => setEditingSelfName(false)}><X /></Button>
            </form>
          ) : (
            <h2 className="flex items-center gap-2 text-xl font-semibold">
              <span className="truncate">{hostName}</span>
              <Button type="button" variant="ghost" size="icon-sm" aria-label={t("desk.editName")}
                className="text-muted-foreground" onClick={() => {
                  setSelfNameDraft(agentHostStatus?.host_name ?? ""); setEditingSelfName(true);
                }}><Pencil className="size-3.5" /></Button>
            </h2>
          )}
        </div>}
        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="flex items-center gap-2 font-medium" role="status">
            <span className={listening ? "size-2 rounded-full bg-emerald-600" : "size-2 rounded-full bg-muted-foreground"} />
            {!agentHostStatus ? t("desk.loading") : !hostAvailable ? t("desk.unavailable") : listening ? t("desk.allowState") : t("desk.pauseState")}
          </p>
          {agentHostStatus?.supported && <Button type="button" variant={listening ? "destructive" : "default"}
            onClick={() => onToggleLocalHosting(!agentHostStatus.listening)}>
            {listening ? t("desk.stopReceiving") : t("proHome.assistAllowBtn")}
          </Button>}
        </div>
        {(() => {
          const macScreenGranted = Boolean(
            desktopPermissions?.screen_capture_granted || agentHostStatus?.screen_capture_granted
          );
          const macInputGranted = Boolean(
            desktopPermissions?.input_control_granted || agentHostStatus?.input_control_granted
          );
          if (
            desktopPermissions?.platform !== "macos" ||
            !desktopPermissions.supported ||
            (macScreenGranted && macInputGranted)
          ) {
            return null;
          }
          const titleKey =
            !macScreenGranted && !macInputGranted
              ? "macosPerm.homeBannerBothTitle"
              : !macScreenGranted
              ? "macosPerm.homeBannerScreenTitle"
              : "macosPerm.homeBannerA11yTitle";
          const descKey =
            !macScreenGranted && !macInputGranted
              ? "macosPerm.homeBannerBothDesc"
              : !macScreenGranted
              ? "macosPerm.homeBannerScreenDesc"
              : "macosPerm.homeBannerA11yDesc";
          return (
            <div
              role="alert"
              className="mt-4 rounded-xl border border-amber-500/40 bg-amber-500/10 px-4 py-3"
            >
              <div className="flex items-start gap-2.5">
                <ShieldAlert className="mt-0.5 size-4 shrink-0 text-amber-500" />
                <div className="min-w-0 flex-1 space-y-2">
                  <div className="text-[13px] font-semibold">{t(titleKey)}</div>
                  <p className="text-xs leading-relaxed text-muted-foreground">{t(descKey)}</p>
                  <div className="flex flex-wrap gap-2">
                    {!macInputGranted && onOpenA11yWizard && (
                      <Button type="button" size="sm" onClick={onOpenA11yWizard}>
                        {t("macosPerm.openA11yBtn")}
                      </Button>
                    )}
                    {!macScreenGranted && onRequestCapturePerm && (
                      <Button
                        type="button"
                        variant={macInputGranted ? "default" : "outline"}
                        size="sm"
                        onClick={onRequestCapturePerm}
                      >
                        {t("macosPerm.openScreenBtn")}
                      </Button>
                    )}
                  </div>
                </div>
              </div>
            </div>
          );
        })()}
        <div className="my-5 rounded-xl border px-5 py-4">
          <div className="flex flex-wrap justify-between gap-4">
            <div>
              <p className="text-[13px] text-muted-foreground">{t("proHome.assistLocalIdLabel")}</p>
              <p className="mt-1 select-text text-2xl font-semibold tracking-wide tabular-nums">{formattedLocalPeerCode}</p>
              {!localPeerCodeRaw ? (
                <p className="mt-2 text-xs text-muted-foreground">{t("desk.idSetup")}</p>
              ) : !account?.signed_in && !privateCloud?.enabled ? (
                <p className="mt-2 text-xs text-muted-foreground">{t("desk.idLanOnlyNotice")}</p>
              ) : null}
            </div>
            <div>
              <p className="text-[13px] text-muted-foreground">{t("proHome.assistDynCodeLabel")}</p>
              <p className="mt-1 select-text text-base font-medium tabular-nums">
                {agentHostStatus?.dynamic_token || (passwordSet ? t("proHome.assistStaticPinActive") : "— — — —")}
              </p>
              {agentHostStatus?.dynamic_token && passwordSet && <p className="text-xs text-muted-foreground">{t("proHome.assistDualCredentialSub")}</p>}
            </div>
          </div>
          <Separator className="my-4" />
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="flex items-center gap-1.5 text-[13px] text-muted-foreground"><ShieldCheck className="size-4" />{t("desk.privacy")}</p>
            <Button type="button" variant="outline" size="sm" onClick={copyInvite}><Copy />{t("desk.copyInvite")}</Button>
          </div>
        </div>
        {agentHostStatus?.supported && <div className="flex items-center gap-5 py-3">
          <div className="flex-1">
            <Label htmlFor="ku-lan">{t("desk.localOnly")}</Label>
            <p id="ku-lan-explain" className="mt-1.5 text-[13px] text-muted-foreground">{t("desk.localHint")}</p>
          </div>
          <Switch id="ku-lan" aria-describedby="ku-lan-explain" checked={Boolean(agentHostStatus.lan_only_mode)}
            onCheckedChange={next => {
              if (onUpdateHostPreferences) onUpdateHostPreferences({lanOnlyMode: next});
              else void remoteApi.setAgentHostPreferences({lanOnlyMode: next});
            }}/>
        </div>}
        <div className="mt-2 flex flex-wrap items-start justify-between gap-2 border-t pt-4">
          <LanAddress model={model} />
          <Button type="button" variant="link" size="sm" className="ml-auto px-0" onClick={() => onOpenSettings("security")}>
            {t("desk.accessSettings")}<ArrowUpRight />
          </Button>
        </div>
      </TabsContent>
    </Tabs>
  </section>;
}

function LanAddress({model:{agentHostStatus, t, onShowToast}}: {model:DesktopSplitHomeProps}) {
  const lanPort = agentHostStatus?.krp_port || 17582;
  const fmtLanHostPort = (ip: string) => (ip.includes(":") && !ip.startsWith("[") ? "["+ip+"]" : ip) + ":" + lanPort;
  const addresses = (agentHostStatus?.local_lan_ips ?? []).map(ip => (ip ?? "").trim()).filter(Boolean).map(fmtLanHostPort);
  const host = agentHostStatus?.host_name?.trim() || "";
  if (!addresses.length && !host) return null;
  const target = addresses[0] || (host + ":" + lanPort);
  return <Collapsible className="min-w-0 flex-1">
    <CollapsibleTrigger asChild>
      <Button variant="ghost" size="sm" className="group -ml-2"><ChevronDown className="group-data-[state=open]:rotate-180" />{t("desk.directInfo")}</Button>
    </CollapsibleTrigger>
    <CollapsibleContent className="flex items-center gap-2 py-2">
      <div className="min-w-0 flex-1 select-text text-xs break-all">
        {addresses.length && host ? t("kuku.lanDirectInfoValue", {addr: target, host}) : addresses[0] || t("kuku.lanDirectHostOnlyValue",{host,port:lanPort})}
        {addresses.length > 1 && <div className="mt-1 text-muted-foreground">{addresses.slice(1).join(" / ")}</div>}
      </div>
      <Button type="button" size="icon-sm" variant="outline" aria-label={t("kuku.lanDirectCopyBtn")} onClick={() => {
        void copyTextSafe(target).then(ok => onShowToast(ok ? t("kuku.lanDirectCopiedToast") : t("desk.copyFailed")));
      }}><Copy /></Button>
    </CollapsibleContent>
  </Collapsible>;
}
