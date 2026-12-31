import { useParams } from "react-router";
import useSWR from "swr";
import { fileUrl, get, getAllOf } from "../api";
import Changelog from "../components/changelog";
import { PackageIcon } from "../components/image";
import NotFoundPage from "./not-found";

/** Group builds by system: "DSM 7.x", "SRM 1.x", ... */
function bySystem(builds) {
    const groups = {};
    for (const build of builds) {
        const major = build.firmware.split(".")[0];
        const system = `${major === "1" ? "SRM" : "DSM"} ${major}.x`;
        (groups[system] ??= []).push(build);
    }
    return Object.entries(groups);
}

async function load([, name]) {
    const [details, versions, builds] = await Promise.all([
        get(`/api/package/${encodeURIComponent(name)}`),
        getAllOf("version", name),
        getAllOf("build", name),
    ]);
    versions.sort((a, b) => b.revision - a.revision);
    // builds without a file cannot be downloaded
    return { details, versions, builds: builds.filter((build) => build.path) };
}

export default function PackagePage() {
    const { name } = useParams();
    const { data, error } = useSWR(["package", name], load);
    if (error?.status === 404) return <NotFoundPage />;
    if (error) return <p className="text-red-500 font-bold p-4">{error.message}</p>;
    if (!data) return <p className="p-4">Loading...</p>;
    const { details, versions, builds } = data;

    return (
        <main className="max-w-6xl mx-auto px-2">
            <title>{`SynoCommunity - ${details.displayname ?? name}`}</title>
            <div className="sm:flex">
                <PackageIcon className="rounded-xl mb-2 mr-4" name={name} revision={details.revision} />
                <div className="my-4">
                    <h1 className="mb-2 text-4xl">{details.displayname ?? name}</h1>
                    {details.author && <p>Author: {details.author}</p>}
                    <p>{details.description}</p>
                </div>
            </div>
            {versions.map((version) => (
                <section key={version.id} className="border-t dark:border-gray-600 py-2">
                    <h2 className="font-bold text-xl">
                        Version{" "}
                        <span className="font-medium">
                            {version.upstream_version}-{version.revision}
                        </span>
                        {version.report_url && (
                            <span className="ml-2 px-2 py-1 text-sm rounded-full bg-red-600 text-white">beta</span>
                        )}
                    </h2>
                    <Changelog html={version.changelog} />
                    <h3 className="font-bold text-xl">Date</h3>
                    <p className="mb-2">{version.insert_date.replace("T", " ").split(".")[0]}</p>
                    <h3 className="font-bold text-xl">Downloads / Architectures / Builds</h3>
                    {bySystem(builds.filter((build) => build.revision === version.revision)).map(([system, group]) => (
                        <div key={system}>
                            <p>{system}:</p>
                            <p className="flex flex-wrap">
                                {group.map((build) =>
                                    build.architectures.map((arch) => (
                                        <a
                                            key={`${build.id}-${arch}`}
                                            title={
                                                build.active
                                                    ? undefined
                                                    : "Inactive: manual installation only. This package might be under development and have pending issues."
                                            }
                                            className={`px-3 py-1 m-1 rounded-full text-white hover:bg-gray-700 ${build.active ? "bg-gray-800 dark:bg-black" : "bg-gray-500 dark:bg-gray-600"}`}
                                            href={fileUrl(build.path)}
                                        >
                                            {arch}
                                        </a>
                                    )),
                                )}
                            </p>
                        </div>
                    ))}
                </section>
            ))}
        </main>
    );
}
