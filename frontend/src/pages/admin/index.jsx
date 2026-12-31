import { Link } from "react-router";
import useSWR from "swr";
import { get } from "../../api";
import { DetailsLink } from "../../components/details";
import DownloadCharts from "../../components/download-charts";
import Table from "../../components/table";
import { formatBoolean, formatCount, formatDay, formatSize, versionName } from "../../format";
import { useProfile } from "../../profile";

const versionColumns = [
    {
        header: "Version",
        cell: (row) => (
            <DetailsLink to={`/admin/version/${row.id}`}>
                {row.package} {versionName(row)}
            </DetailsLink>
        ),
    },
    { header: "Size", nowrap: true, cell: (row) => formatSize(row.total_size) },
    { header: "All active", cell: (row) => formatBoolean(row.all_builds_active) },
    { header: "Downloads (90 days)", cell: (row) => formatCount(row.recent_download_count) },
    { header: "Added", nowrap: true, cell: (row) => formatDay(row.insert_date) },
];

export default function AdminPage() {
    const { profile, publishes, managesPackages, error } = useProfile();
    if (error) return <p className="text-red-500 font-bold my-4">{error.message}</p>;
    if (!profile) return <p className="my-4">Loading...</p>;
    return (
        <>
            <h1 className="text-2xl my-4">Admin</h1>
            {publishes ? (
                <Dashboard managesPackages={managesPackages} />
            ) : (
                <p>
                    Welcome {profile.username}. An administrator can let you publish packages. Until then you can edit{" "}
                    <DetailsLink to="/admin/profile">your profile</DetailsLink>.
                </p>
            )}
        </>
    );
}

function Dashboard({ managesPackages }) {
    const { data, error } = useSWR("/api/admin/dashboard", get);
    if (error) return <p className="text-red-500 font-bold">{error.message}</p>;
    if (!data) return <p>Loading...</p>;
    return (
        <>
            {!managesPackages && <p className="mb-4">For the packages you maintain.</p>}
            <div className="grid grid-cols-2 md:grid-cols-3 xl:grid-cols-5 gap-4">
                <Tile label="Packages" value={data.packages} to={managesPackages && "/admin/package"} />
                <Tile label="Builds" value={data.builds} to="/admin/build" />
                <Tile label="Inactive builds" value={data.inactive_builds} to="/admin/build?active=false" />
                <Tile label="Downloads in 90 days" value={data.recent_downloads} />
                {data.unconfirmed_users !== null && (
                    <Tile label="Unconfirmed users" value={data.unconfirmed_users} to="/admin/user" />
                )}
            </div>
            <h2 className="text-xl mt-6">Newest versions</h2>
            <Table rows={data.versions} columns={versionColumns} />
            <DownloadCharts />
        </>
    );
}

function Tile({ label, value, to }) {
    const content = (
        <>
            <span className="block text-sm text-gray-600 dark:text-gray-400">{label}</span>
            <span className="block text-2xl font-semibold">{formatCount(value)}</span>
        </>
    );
    const className = "bg-white dark:bg-gray-900 shadow-md rounded-sm p-4";
    if (!to) return <div className={className}>{content}</div>;
    return (
        <Link to={to} className={`${className} hover:bg-gray-100 dark:hover:bg-gray-700`}>
            {content}
        </Link>
    );
}
