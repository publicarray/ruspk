import { useState } from "react";
import { post } from "../../api";
import Button from "../../components/button";
import DataTable, { useList } from "../../components/data-table";
import Field from "../../components/field";
import Modal from "../../components/modal";
import Search from "../../components/search";

const columns = [{ header: "Code", sort: "code", cell: (row) => row.code }];

export default function ServicePage() {
    const list = useList("admin/service", "code");
    const [isOpen, setIsOpen] = useState(false);

    async function add(form) {
        await post("/api/service", { code: form.get("code") });
        list.refresh();
    }

    return (
        <>
            <h1 className="text-2xl my-4">Service</h1>
            <p className="mb-4">
                Services of DSM that packages can depend on with <code>install_dep_services</code>.
            </p>
            <Search list={list} label="Search" />
            <DataTable list={list} columns={columns} />
            <Button onClick={() => setIsOpen(true)}>Add Service</Button>
            <Modal isOpen={isOpen} onClose={() => setIsOpen(false)} title="Add Service" submitLabel="Add" onSubmit={add}>
                <Field data-autofocus label="Code:" name="code" pattern="\S+" title="No spaces" maxLength="30" required />
            </Modal>
        </>
    );
}
