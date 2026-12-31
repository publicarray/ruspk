import { useState } from "react";
import { useParams } from "react-router";
import useSWR from "swr";
import { fileUrl, get } from "../api";
import { useArch } from "../arch";
import { ArchivedBadge, DownloadsBadge } from "../components/badges";
import Changelog from "../components/changelog";
import DeviceFilter from "../components/device-filter";
import { PackageIcon } from "../components/image";
import { formatDate } from "../format";
import NotFoundPage from "./not-found";

const FEW_DOWNLOADS = 6;

/** Group builds by system: "DSM 7.x", "SRM 1.x", ... */
function bySystem(builds) {
    const groups = {};
    for (const build of builds) {
        const major = build.firmware_min.split(".")[0];
        const system = `${major === "1" ? "SRM" : "DSM"} ${major}.x`;
        (groups[system] ??= []).push(build);
    }
    return Object.entries(groups);
}

/** Versions with builds for an architecture, and only those builds. One file often is for many architectures. */
function forArch(versions, arch) {
    if (!arch) return versions;
    const limit = (build) => ({
        ...build,
        architectures: build.architectures.filter((code) => code === arch || code === "noarch"),
    });
    return versions
        .map((version) => ({
            ...version,
            builds: version.builds.map(limit).filter((build) => build.architectures.length),
        }))
        .filter((version) => version.builds.length);
}

function Screenshot({ path, name }) {
    const [missing, setMissing] = useState(false);
    if (missing) return null;
    return (
        <a href={fileUrl(path)} target="_blank" rel="noreferrer" className="shrink-0">
            <img
                src={fileUrl(path)}
                alt={`Screenshot of ${name}`}
                className="h-48 rounded-md border dark:border-gray-600"
                onError={() => setMissing(true)}
            />
        </a>
    );
}

function Build({ build }) {
    const range = build.firmware_max ? `${build.firmware_min}-${build.firmware_max}` : build.firmware_min;
    return build.architectures.map((arch) => (
        <a
            key={arch}
            title={
                build.active
                    ? undefined
                    : "Inactive: manual installation only. This package might be under development and have pending issues."
            }
            className={`px-3 py-1 m-1 rounded-full text-white hover:bg-gray-700 ${build.active ? "bg-gray-800 dark:bg-black" : "bg-gray-500 dark:bg-gray-600"}`}
            href={fileUrl(build.path)}
        >
            {range} {arch}
        </a>
    ));
}

/** Without a device there can be dozens of downloads, so they are folded away. */
function Downloads({ builds, limited }) {
    const list = bySystem(builds).map(([system, builds]) => (
        <div key={system}>
            <p>{system}:</p>
            <p className="flex flex-wrap">
                {builds.map((build) => (
                    <Build key={build.id} build={build} />
                ))}
            </p>
        </div>
    ));
    const count = builds.reduce((sum, build) => sum + build.architectures.length, 0);
    if (limited || count <= FEW_DOWNLOADS) return list;
    return (
        <details>
            <summary className="cursor-pointer text-blue-600 dark:text-blue-400">
                Show the downloads for all architectures ({count})
            </summary>
            {list}
        </details>
    );
}

export default function PackagePage() {
    const { name } = useParams();
    const { arch, model, choose } = useArch();
    const { data, error } = useSWR(`/api/package/${encodeURIComponent(name)}`, get);
    if (error?.status === 404) return <NotFoundPage />;
    if (error) return <p className="text-red-500 font-bold p-4">{error.message}</p>;
    if (!data) return <p className="p-4">Loading...</p>;
    const title = data.displayname ?? name;
    const versions = forArch(data.versions, arch);

    return (
        <main className="max-w-6xl mx-auto px-2">
            <title>{`SynoCommunity - ${title}`}</title>
            <div className="sm:flex">
                <PackageIcon
                    className={`size-24 md:size-32 shrink-0 object-contain rounded-xl my-4 mr-6 ${data.archived ? "grayscale-60" : ""}`}
                    width="128"
                    height="128"
                    name={name}
                    revision={data.revision}
                />
                <div className="my-4">
                    <h1 className="mb-2 text-4xl">{title}</h1>
                    {data.archived ? <ArchivedBadge /> : <DownloadsBadge count={data.recent_download_count} />}
                    {data.author && <p>Author: {data.author}</p>}
                    <p>{data.description}</p>
                    {data.archived && (
                        <p className="mt-2 font-bold">
                            This package is no longer offered to devices and is not actively maintained.
                        </p>
                    )}
                </div>
            </div>
            {data.screenshots.length > 0 && (
                <div className="flex gap-2 overflow-x-auto my-4">
                    {data.screenshots.map((path) => (
                        <Screenshot key={path} path={path} name={title} />
                    ))}
                </div>
            )}
            <section className="my-4 p-4 rounded-lg bg-gray-100 dark:bg-gray-900">
                <h2 className="font-bold text-xl mb-2">Which NAS do you have?</h2>
                <DeviceFilter arch={arch} model={model} choose={choose} />
                {arch && (
                    <p className="mt-2">
                        {versions.length ? "Showing downloads for " : "There are no downloads for "}
                        <strong>{model ? `${model} (${arch})` : arch}</strong>.{" "}
                        <button
                            type="button"
                            className="text-blue-600 dark:text-blue-400 hover:underline"
                            onClick={() => choose("")}
                        >
                            Show all
                        </button>
                    </p>
                )}
            </section>
            {versions.map((version) => (
                <section key={version.id} className="border-t dark:border-gray-600 py-2">
                    <h2 className="font-bold text-xl">
                        Version{" "}
                        <span className="font-medium">
                            {version.upstream_version}-{version.revision}
                        </span>
                        {version.beta && (
                            <span className="ml-2 px-2 py-1 text-sm rounded-full bg-red-600 text-white">beta</span>
                        )}
                    </h2>
                    <Changelog html={version.changelog} />
                    <h3 className="font-bold text-xl">Date</h3>
                    <p className="mb-2">{formatDate(version.insert_date)}</p>
                    <h3 className="font-bold text-xl">Downloads</h3>
                    <Downloads builds={version.builds} limited={arch !== ""} />
                </section>
            ))}
        </main>
    );
}
