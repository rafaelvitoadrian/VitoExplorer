use super::*;
use std::{mem::ManuallyDrop, ptr};
use windows::{
    Win32::{
        Foundation::HANDLE,
        System::{
            Com::StructuredStorage::{
                CAUB, PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0 as Data,
            },
            DistributedTransactionCoordinator::ITransaction,
            MessageQueuing::*,
            Variant::*,
        },
    },
    core::{HRESULT, HSTRING, PCWSTR, PWSTR},
};

impl From<windows::core::Error> for Error {
    fn from(e: windows::core::Error) -> Self {
        Self::Native(e.message(), e.code().0)
    }
}
fn wide(s: &str) -> Result<HSTRING> {
    if s.contains('\0') {
        return Err(Error::Invalid("NUL dalam nama"));
    }
    Ok(HSTRING::from(s))
}
// windows-rs PROPVARIANT::drop uses PropVariantClear, which cannot free
// borrowed Rust buffers or MQFreeMemory outputs. Suppress it from construction
// onward, including temporaries. ManuallyDrop has the same ABI as PROPVARIANT.
type Value = ManuallyDrop<PROPVARIANT>;
fn val(vt: VARENUM, data: Data) -> Value {
    ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt,
                Anonymous: data,
                ..Default::default()
            }),
        },
    })
}
fn number(x: u32) -> Value {
    val(VT_UI4, Data { ulVal: x })
}
fn byte(x: u8) -> Value {
    val(VT_UI1, Data { bVal: x })
}
fn bytes(b: &mut [u8]) -> Value {
    val(
        VT_VECTOR | VT_UI1,
        Data {
            caub: CAUB {
                cElems: b.len() as u32,
                pElems: b.as_mut_ptr(),
            },
        },
    )
}
fn string(b: &mut [u16]) -> Value {
    val(
        VT_LPWSTR,
        Data {
            pwszVal: PWSTR(b.as_mut_ptr()),
        },
    )
}
fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn null() -> Value {
    val(VT_NULL, Data::default())
}

// Only VT_NULL output slots belong to MSMQ. All input and receive buffers
// remain owned by Rust through the synchronous call. Never PropVariantClear them.
struct Props {
    ids: Vec<u32>,
    values: Vec<Value>,
    status: Vec<HRESULT>,
    allocated: Vec<usize>,
}
impl Props {
    fn new(fields: impl IntoIterator<Item = (u32, Value)>) -> Self {
        let (ids, values): (Vec<_>, Vec<_>) = fields.into_iter().unzip();
        let allocated = values
            .iter()
            .enumerate()
            .filter_map(|(i, v)| unsafe { (v.Anonymous.Anonymous.vt == VT_NULL).then_some(i) })
            .collect();
        Self {
            status: vec![HRESULT(0); ids.len()],
            ids,
            values,
            allocated,
        }
    }
    fn check(&self) -> Result<()> {
        for code in &self.status {
            code.ok()?;
        }
        Ok(())
    }
    fn get(&self, id: u32, tag: VARENUM) -> Result<&Data> {
        let i = self
            .ids
            .iter()
            .position(|x| *x == id)
            .ok_or(Error::Invalid("Properti tidak diminta"))?;
        // Every value is initialized before entering MSMQ. Check the discriminant
        // before accessing the corresponding data union in the typed readers.
        let field = unsafe { &*self.values[i].Anonymous.Anonymous };
        if field.vt != tag {
            return Err(Error::Invalid("Tipe properti MSMQ tidak sesuai"));
        }
        Ok(&field.Anonymous)
    }
    fn u32(&self, id: u32) -> Result<u32> {
        unsafe { Ok(self.get(id, VT_UI4)?.ulVal) }
    }
    fn u8(&self, id: u32) -> Result<u8> {
        unsafe { Ok(self.get(id, VT_UI1)?.bVal) }
    }
    fn text(&self, id: u32) -> Result<String> {
        let p = unsafe { self.get(id, VT_LPWSTR)?.pwszVal };
        if p.is_null() {
            return Ok(String::new());
        }
        unsafe {
            p.to_string()
                .map_err(|_| Error::Invalid("UTF-16 tidak valid"))
        }
    }
    fn msg(&mut self) -> MQMSGPROPS {
        MQMSGPROPS {
            cProp: self.ids.len() as u32,
            aPropID: self.ids.as_mut_ptr(),
            aPropVar: self.values.as_mut_ptr().cast(),
            aStatus: self.status.as_mut_ptr(),
        }
    }
    fn queue(&mut self) -> MQQUEUEPROPS {
        MQQUEUEPROPS {
            cProp: self.ids.len() as u32,
            aPropID: self.ids.as_mut_ptr(),
            aPropVar: self.values.as_mut_ptr().cast(),
            aStatus: self.status.as_mut_ptr(),
        }
    }
}
impl Drop for Props {
    fn drop(&mut self) {
        for &i in &self.allocated {
            // The output allocator for MQGetQueueProperties, MQLocateNext and
            // MQMgmtGetInfo is MQFreeMemory, including each member of a string vector.
            unsafe {
                let field = &*self.values[i].Anonymous.Anonymous;
                let data = &field.Anonymous;
                let addr: *mut std::ffi::c_void = match field.vt {
                    VT_LPWSTR if self.ids[i] != PROPID_MGMT_QUEUE_SUBQUEUE_NAMES => {
                        data.pwszVal.0.cast()
                    }
                    VT_CLSID => data.puuid.cast(),
                    tag if tag == VT_VECTOR | VT_LPWSTR
                        || (tag == VT_LPWSTR
                            && self.ids[i] == PROPID_MGMT_QUEUE_SUBQUEUE_NAMES) =>
                    {
                        let list = data.calpwstr;
                        if list.pElems.is_null() {
                            continue;
                        }
                        for n in 0..list.cElems as usize {
                            let s = *list.pElems.add(n);
                            if !s.is_null() {
                                MQFreeMemory(s.0.cast())
                            }
                        }
                        list.pElems.cast()
                    }
                    _ => continue,
                };
                if !addr.is_null() {
                    MQFreeMemory(addr)
                }
            }
        }
    }
}

fn management(host: &str, object: &str, ids: &[u32]) -> Result<Props> {
    let host = wide(host)?;
    let mut fields = Props::new(ids.iter().map(|&id| (id, null())));
    let mut p = MQMGMTPROPS {
        cProp: ids.len() as u32,
        aPropID: fields.ids.as_mut_ptr(),
        aPropVar: fields.values.as_mut_ptr().cast(),
        aStatus: ptr::null_mut(),
    };
    let computer = if host == "." {
        PCWSTR::null()
    } else {
        PCWSTR(host.as_ptr())
    };
    unsafe { MQMgmtGetInfo(computer, &wide(object)?, &mut p)? }
    Ok(fields)
}
pub fn stats(host: &str, format: &str) -> Result<(u32, u32)> {
    let f = management(
        host,
        &format!("QUEUE={format}"),
        &[
            PROPID_MGMT_QUEUE_MESSAGE_COUNT,
            PROPID_MGMT_QUEUE_BYTES_IN_QUEUE,
        ],
    )?;
    Ok((
        f.u32(PROPID_MGMT_QUEUE_MESSAGE_COUNT)?,
        f.u32(PROPID_MGMT_QUEUE_BYTES_IN_QUEUE)?,
    ))
}
pub fn private_queues(host: &str) -> Result<Vec<String>> {
    machine_list(host, PROPID_MGMT_MSMQ_PRIVATEQ)
}
pub fn application_identity(host: &str, format: &str) -> Result<String> {
    let id = PROPID_MGMT_QUEUE_FORMATNAME;
    // Open for peek first so an inactive application queue appears in management.
    let _active = Queue::open(format, MQ_PEEK_ACCESS)?;
    let name = management(host, &format!("QUEUE={format}"), &[id])?
        .text(id)?
        .to_ascii_uppercase();
    if (name.starts_with("PUBLIC=") || name.starts_with("PRIVATE=")) && !name.contains(';') {
        Ok(name)
    } else {
        Err(Error::Invalid(
            "MSMQ did not return a canonical application queue identity",
        ))
    }
}
pub fn management_transactional(host: &str, format: &str) -> Result<bool> {
    let id = PROPID_MGMT_QUEUE_XACT;
    let object = format!("QUEUE={format}");
    let props = management(host, &object, &[id]).or_else(|error| {
        // A dormant queue may not have a management record until opened.
        let Ok(_active) = Queue::open(format, MQ_PEEK_ACCESS) else {
            return Err(error);
        };
        management(host, &object, &[id])
    })?;
    match props.text(id)?.as_str() {
        "YES" => Ok(true),
        "NO" => Ok(false),
        _ => Err(Error::Invalid("MSMQ did not verify the transaction mode")),
    }
}
pub fn journal_stats(host: &str, format: &str) -> Result<(u32, u32)> {
    let ids = [
        PROPID_MGMT_QUEUE_JOURNAL_MESSAGE_COUNT,
        PROPID_MGMT_QUEUE_BYTES_IN_JOURNAL,
    ];
    let f = management(host, &format!("QUEUE={format}"), &ids)?;
    Ok((f.u32(ids[0])?, f.u32(ids[1])?))
}
#[derive(Debug, PartialEq, Eq)]
pub struct OutgoingStatus {
    pub state: String,
    pub count: u32,
    pub bytes: u32,
}
pub fn outgoing_status(host: &str, format: &str) -> Result<OutgoingStatus> {
    let fields = management(
        host,
        &format!("QUEUE={format}"),
        &[
            PROPID_MGMT_QUEUE_LOCATION,
            PROPID_MGMT_QUEUE_STATE,
            PROPID_MGMT_QUEUE_MESSAGE_COUNT,
            PROPID_MGMT_QUEUE_BYTES_IN_QUEUE,
        ],
    )?;
    if !fields
        .text(PROPID_MGMT_QUEUE_LOCATION)?
        .eq_ignore_ascii_case("REMOTE")
    {
        return Err(Error::Invalid("Select an outgoing queue"));
    }
    Ok(OutgoingStatus {
        state: fields.text(PROPID_MGMT_QUEUE_STATE)?,
        count: fields.u32(PROPID_MGMT_QUEUE_MESSAGE_COUNT)?,
        bytes: fields.u32(PROPID_MGMT_QUEUE_BYTES_IN_QUEUE)?,
    })
}
pub fn set_outgoing_paused(
    host: &str,
    format: &str,
    expected: &OutgoingStatus,
    pause: bool,
) -> Result<()> {
    if &outgoing_status(host, format)? != expected {
        return Err(Error::Invalid(
            "Outgoing queue changed. Review its status again.",
        ));
    }
    let machine = wide(host)?;
    let computer = if host == "." {
        PCWSTR::null()
    } else {
        PCWSTR(machine.as_ptr())
    };
    let action = if pause {
        QUEUE_ACTION_PAUSE
    } else {
        QUEUE_ACTION_RESUME
    };
    unsafe { MQMgmtAction(computer, &wide(&format!("QUEUE={format}"))?, action)? }
    Ok(())
}
pub fn outgoing_queues(host: &str) -> Result<Vec<String>> {
    // ACTIVEQUEUES contains format names of both local and outbound queues.
    // Check location on the manager, never open the remote destination here.
    let mut out = Vec::new();
    for format in machine_list(host, PROPID_MGMT_MSMQ_ACTIVEQUEUES)? {
        let f = management(
            host,
            &format!("QUEUE={format}"),
            &[PROPID_MGMT_QUEUE_LOCATION],
        )?;
        if f.text(PROPID_MGMT_QUEUE_LOCATION)?
            .eq_ignore_ascii_case("REMOTE")
        {
            out.push(format);
        }
    }
    Ok(out)
}
fn machine_list(host: &str, id: u32) -> Result<Vec<String>> {
    let f = management(host, "MACHINE", &[id])?;

    string_list(&f, id)
}
pub fn subqueues(parent: &str) -> Result<Vec<String>> {
    let id = PROPID_MGMT_QUEUE_SUBQUEUE_NAMES;
    let info = management(".", &format!("QUEUE={parent}"), &[id])?;
    string_list(&info, id)
}
fn string_list(f: &Props, id: u32) -> Result<Vec<String>> {
    let data = f.get(id, VT_VECTOR | VT_LPWSTR).or_else(|error| {
        // This property is documented as VT_LPWSTR with a CALPWSTR union member.
        if id == PROPID_MGMT_QUEUE_SUBQUEUE_NAMES {
            f.get(id, VT_LPWSTR)
        } else {
            Err(error)
        }
    })?;
    let list = unsafe { data.calpwstr };

    let mut names = Vec::new();
    if list.pElems.is_null() {
        return Ok(names);
    }
    for i in 0..list.cElems as usize {
        let name = unsafe { (*list.pElems.add(i)).to_string() }
            .map_err(|_| Error::Invalid("Nama queue tidak valid"))?;
        names.push(name);
    }
    Ok(names)
}
struct Directory(HANDLE);
impl Drop for Directory {
    fn drop(&mut self) {
        unsafe {
            let _ = MQLocateEnd(self.0);
        }
    }
}
pub fn public_queues(host: &str) -> Result<Vec<String>> {
    let mut id = if host.contains('.') {
        PROPID_Q_PATHNAME_DNS
    } else {
        PROPID_Q_PATHNAME
    };
    let columns = MQCOLUMNSET {
        cCol: 1,
        aCol: &mut id,
    };
    let query = Directory(unsafe { MQLocateBegin(PCWSTR::null(), None, &columns, ptr::null())? });
    let mut paths = Vec::new();
    loop {
        let mut field = Props::new([(id, null())]);
        let mut n = 1;
        unsafe { MQLocateNext(query.0, &mut n, field.values.as_mut_ptr().cast())? }
        if n == 0 {
            break;
        }
        let path = field.text(id)?;
        if path
            .split('\\')
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case(host))
        {
            paths.push(path)
        }
    }
    Ok(paths)
}
pub fn computer_name() -> Result<String> {
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    unsafe {
        windows::Win32::System::WindowsProgramming::GetComputerNameW(
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
        )?;
    }
    decode(&buf)
}

pub fn format_name(path: &str) -> Result<String> {
    let mut buf = [0; 1024];
    let mut len = buf.len() as u32;
    unsafe { MQPathNameToFormatName(&wide(path)?, PWSTR(buf.as_mut_ptr()), &mut len)? }
    decode(&buf)
}
fn decode(buf: &[u16]) -> Result<String> {
    String::from_utf16(buf.split(|v| *v == 0).next().unwrap_or_default())
        .map_err(|_| Error::Invalid("UTF-16 tidak valid"))
}
pub fn create(path: &str, transactional: bool) -> Result<String> {
    let mut name = utf16(path);
    let mut fields = Props::new([
        (PROPID_Q_PATHNAME, string(&mut name)),
        (PROPID_Q_TRANSACTION, byte(transactional.into())),
    ]);
    let mut buf = [0; 1024];
    let mut len = buf.len() as u32;
    unsafe {
        MQCreateQueue(
            None,
            &mut fields.queue(),
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
        )?
    }
    fields.check()?;
    decode(&buf)
}
pub fn settings(format: &str) -> Result<Settings> {
    let mut f = Props::new(
        [
            PROPID_Q_LABEL,
            PROPID_Q_TRANSACTION,
            PROPID_Q_QUOTA,
            PROPID_Q_JOURNAL,
            PROPID_Q_JOURNAL_QUOTA,
        ]
        .map(|id| (id, null())),
    );
    unsafe { MQGetQueueProperties(&wide(format)?, &mut f.queue())? }
    f.check()?;
    Ok(Settings {
        label: f.text(PROPID_Q_LABEL)?,
        transactional: f.u8(PROPID_Q_TRANSACTION)? != 0,
        quota_kb: f.u32(PROPID_Q_QUOTA)?,
        journal_quota_kb: Some(f.u32(PROPID_Q_JOURNAL_QUOTA)?),
        journal: f.u8(PROPID_Q_JOURNAL)? != 0,
    })
}
pub fn configure(format: &str, s: &Settings) -> Result<()> {
    if s.label.contains('\0') || s.label.encode_utf16().count() > 124 {
        return Err(Error::Invalid("Label queue tidak valid"));
    }
    let mut label = utf16(&s.label);
    let mut values = vec![
        (PROPID_Q_LABEL, string(&mut label)),
        (PROPID_Q_QUOTA, number(s.quota_kb)),
        (PROPID_Q_JOURNAL, byte(s.journal.into())),
    ];
    if let Some(kb) = s.journal_quota_kb {
        values.push((PROPID_Q_JOURNAL_QUOTA, number(kb)));
    }
    let mut f = Props::new(values);
    unsafe { MQSetQueueProperties(&wide(format)?, &mut f.queue())? }
    f.check()
}
pub fn delete(format: &str) -> Result<()> {
    unsafe { MQDeleteQueue(&wide(format)?)? }
    Ok(())
}
struct Queue(isize);
impl Queue {
    fn open(format: &str, access: MQACCESS) -> Result<Self> {
        Ok(Self(unsafe {
            MQOpenQueue(&wide(format)?, access.0 as u32, MQ_DENY_NONE.0 as u32)?
        }))
    }
}
impl Drop for Queue {
    fn drop(&mut self) {
        unsafe {
            let _ = MQCloseQueue(self.0);
        }
    }
}
pub fn purge(format: &str) -> Result<()> {
    let q = Queue::open(format, MQ_RECEIVE_ACCESS)?;
    unsafe { MQPurgeQueue(q.0)? }
    Ok(())
}
pub struct Cursor {
    queue: Queue,
    handle: HANDLE,
    started: bool,
}
impl Drop for Cursor {
    fn drop(&mut self) {
        unsafe {
            let _ = MQCloseCursor(self.handle);
        }
    }
}
impl Cursor {
    pub fn open(format: &str) -> Result<Self> {
        let queue = Queue::open(format, MQ_PEEK_ACCESS)?;
        let handle = unsafe { MQCreateCursor(queue.0)? };
        Ok(Self {
            queue,
            handle,
            started: false,
        })
    }
    pub fn page(&mut self, limit: usize) -> Result<Vec<Header>> {
        let mut rows = Vec::new();
        for _ in 0..limit.min(1000) {
            let mut label = [0u16; 251];
            let mut id = [0; 20];
            let mut correlation = [0; 20];
            let mut f = Props::new([
                (PROPID_M_MSGID, bytes(&mut id)),
                (PROPID_M_CORRELATIONID, bytes(&mut correlation)),
                (PROPID_M_LOOKUPID, val(VT_UI8, Data::default())),
                (PROPID_M_LABEL, string(&mut label)),
                (PROPID_M_LABEL_LEN, number(251)),
                (PROPID_M_BODY_SIZE, number(0)),
                (PROPID_M_EXTENSION_LEN, number(0)),
                (PROPID_M_BODY_TYPE, number(0)),
                (PROPID_M_APPSPECIFIC, number(0)),
                (PROPID_M_PRIORITY, byte(0)),
                (PROPID_M_DELIVERY, byte(0)),
                (PROPID_M_CLASS, val(VT_UI2, Data::default())),
                (PROPID_M_SENTTIME, number(0)),
                (PROPID_M_ARRIVEDTIME, number(0)),
            ]);
            let action = if self.started {
                MQ_ACTION_PEEK_NEXT
            } else {
                MQ_ACTION_PEEK_CURRENT
            };
            let result = unsafe {
                MQReceiveMessage(
                    self.queue.0,
                    0,
                    action,
                    Some(&mut f.msg()),
                    None,
                    None,
                    Some(self.handle),
                    None,
                )
            };
            if let Err(e) = result {
                if e.code().0 == MQ_ERROR_IO_TIMEOUT.0 {
                    break;
                }
                return Err(e.into());
            }
            self.started = true;
            f.check()?;
            rows.push(Header {
                key: Key {
                    lookup: unsafe { f.get(PROPID_M_LOOKUPID, VT_UI8)?.uhVal },
                    id,
                },
                label: decode(&label)?,
                size: f.u32(PROPID_M_BODY_SIZE)?,
                extension_size: f.u32(PROPID_M_EXTENSION_LEN)?,
                body_type: f.u32(PROPID_M_BODY_TYPE)?,
                app_specific: f.u32(PROPID_M_APPSPECIFIC)?,
                sent: f.u32(PROPID_M_SENTTIME)?,
                arrived: f.u32(PROPID_M_ARRIVEDTIME)?,
                priority: f.u8(PROPID_M_PRIORITY)?,
                delivery: f.u8(PROPID_M_DELIVERY)?,
                correlation,
                class: unsafe { f.get(PROPID_M_CLASS, VT_UI2)?.uiVal },
                ..Header::default()
            });
        }
        Ok(rows)
    }
}

pub struct Transaction(Option<ITransaction>);
impl Transaction {
    pub fn begin() -> Result<Self> {
        Ok(Self(Some(unsafe { MQBeginTransaction()? })))
    }
    /// A remote receive must be enlisted in an external DTC transaction.
    /// Never substitute an internal transaction if the coordinator is unavailable.
    pub fn distributed() -> Result<Self> {
        use windows::{
            Win32::System::DistributedTransactionCoordinator::{
                DtcGetTransactionManager, ISOLATIONLEVEL_SERIALIZABLE, ITransactionDispenser,
                XACTOPT,
            },
            core::{Interface, PCSTR},
        };
        let mut raw = ptr::null_mut();
        // DTC returns an owned interface of the requested IID. The dispenser
        // and options release their COM references on all return paths.
        unsafe {
            DtcGetTransactionManager(
                PCSTR::null(),
                PCSTR::null(),
                &ITransactionDispenser::IID,
                0,
                0,
                None,
                &mut raw,
            )?;
            if raw.is_null() {
                return Err(Error::Invalid(
                    "MSDTC did not return a transaction dispenser",
                ));
            }
            let dispenser = ITransactionDispenser::from_raw(raw);
            let options = dispenser.GetOptionsObject()?;
            options.SetOptions(&XACTOPT {
                ulTimeout: 60_000,
                ..Default::default()
            })?;
            let tx =
                dispenser.BeginTransaction(None, ISOLATIONLEVEL_SERIALIZABLE.0, 0, &options)?;
            Ok(Self(Some(tx)))
        }
    }
    pub fn commit(mut self) -> Result<()> {
        let tx = self.0.take().expect("active transaction");
        unsafe { tx.Commit(false, 0, 0) }.map_err(|e| Error::Uncertain(e.to_string()))
    }
}
impl Drop for Transaction {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            unsafe {
                let _ = tx.Abort(ptr::null(), false, false);
            }
        }
    }
}
fn lookup(
    q: &Queue,
    key: Key,
    action: u32,
    fields: &mut Props,
    tx: Option<&Transaction>,
) -> Result<()> {
    unsafe {
        MQReceiveMessageByLookupId(
            q.0,
            key.lookup,
            action,
            Some(&mut fields.msg()),
            None,
            None,
            tx.and_then(|t| t.0.as_ref()),
        )?
    }
    fields.check()
}
pub fn peek(format: &str, h: &Header) -> Result<Message> {
    let q = Queue::open(format, MQ_PEEK_ACCESS)?;
    let mut sizes = (h.size, h.extension_size);
    for _ in 0..2 {
        if sizes.0.saturating_add(sizes.1) > 4 * 1024 * 1024 {
            return Err(Error::Invalid("Pesan terlalu besar"));
        }
        let mut body = vec![0; sizes.0.max(1) as usize];
        let mut extension = vec![0; sizes.1.max(1) as usize];
        let mut id = [0; 20];
        let mut destination = [0u16; 4096];
        let mut source = windows::core::GUID::zeroed();
        let mut transaction_id = [0u8; 20];
        let mut f = Props::new([
            (PROPID_M_MSGID, bytes(&mut id)),
            (PROPID_M_DEST_QUEUE, string(&mut destination)),
            (PROPID_M_DEST_QUEUE_LEN, number(4096)),
            (PROPID_M_XACTID, bytes(&mut transaction_id)),
            (PROPID_M_ACKNOWLEDGE, byte(0)),
            (PROPID_M_JOURNAL, byte(0)),
            (PROPID_M_TIME_TO_REACH_QUEUE, number(0)),
            (PROPID_M_TIME_TO_BE_RECEIVED, number(0)),
            (
                PROPID_M_SRC_MACHINE_ID,
                val(VT_CLSID, Data { puuid: &mut source }),
            ),
            (PROPID_M_BODY, bytes(&mut body)),
            (PROPID_M_BODY_SIZE, number(0)),
            (PROPID_M_EXTENSION, bytes(&mut extension)),
            (PROPID_M_EXTENSION_LEN, number(0)),
        ]);
        let result = lookup(&q, h.key, MQ_LOOKUP_PEEK_CURRENT, &mut f, None);
        sizes = (f.u32(PROPID_M_BODY_SIZE)?, f.u32(PROPID_M_EXTENSION_LEN)?);
        if matches!(&result,Err(Error::Native(_,code)) if *code==MQ_ERROR_BUFFER_OVERFLOW.0) {
            continue;
        }
        result?;
        if id != h.key.id || sizes.0 as usize > body.len() || sizes.1 as usize > extension.len() {
            return Err(Error::Invalid("Pesan berubah, muat ulang"));
        }
        body.truncate(sizes.0 as usize);
        extension.truncate(sizes.1 as usize);
        let mut header = h.clone();
        header.source_machine = format!("{source:?}");
        header.destination = decode(&destination)?;
        header.transaction_id = transaction_id;
        header.acknowledge = f.u8(PROPID_M_ACKNOWLEDGE)?;
        header.journal = f.u8(PROPID_M_JOURNAL)?;
        header.time_to_be_received = f.u32(PROPID_M_TIME_TO_BE_RECEIVED)?;
        header.time_to_reach_queue = f.u32(PROPID_M_TIME_TO_REACH_QUEUE)?;
        (header.size, header.extension_size) = sizes;
        return Ok(Message {
            header,
            body,
            extension,
        });
    }
    Err(Error::Invalid("Ukuran body atau extension berubah"))
}
pub fn move_to_subqueue(
    source: &str,
    destination: &str,
    keys: &[Key],
    transactional: bool,
) -> Result<()> {
    let operation = || -> Result<()> {
        let source = Queue::open(source, MQ_RECEIVE_ACCESS)?;
        let destination = Queue::open(destination, MQACCESS(MQ_MOVE_ACCESS as i32))?;
        let tx = transactional.then(Transaction::begin).transpose()?;
        for key in keys {
            let mut id = [0; 20];
            let mut props = Props::new([(PROPID_M_MSGID, bytes(&mut id))]);
            lookup(&source, *key, MQ_LOOKUP_PEEK_CURRENT, &mut props, None)?;
            if id != key.id {
                return Err(Error::Invalid("Message identity changed"));
            }
        }
        for (index, key) in keys.iter().enumerate() {
            let result = unsafe {
                MQMoveMessage(
                    source.0,
                    destination.0,
                    key.lookup,
                    tx.as_ref().and_then(|t| t.0.as_ref()),
                )
            };
            if let Err(error) = result {
                if tx.is_none() {
                    return Err(Error::PartialMove(index, error.message()));
                }
                return Err(error.into());
            }
        }
        if let Some(tx) = tx {
            tx.commit()?;
        }
        Ok(())
    };
    operation()
}
pub fn remove(format: &str, key: Key, tx: Option<&Transaction>) -> Result<()> {
    let q = Queue::open(format, MQ_RECEIVE_ACCESS)?;
    let mut id = [0; 20];
    let mut f = Props::new([(PROPID_M_MSGID, bytes(&mut id))]);
    lookup(&q, key, MQ_LOOKUP_PEEK_CURRENT, &mut f, None)?;
    if id != key.id {
        return Err(Error::Invalid("ID pesan berubah"));
    }
    lookup(&q, key, MQ_LOOKUP_RECEIVE_CURRENT, &mut f, tx)?;
    if id != key.id {
        return Err(Error::Invalid("Unexpected message ID on receive"));
    }
    Ok(())
}
pub fn send(format: &str, msg: &Message, tx: Option<&Transaction>) -> Result<[u8; 20]> {
    msg.validate()?;
    let q = Queue::open(format, MQ_SEND_ACCESS)?;
    let mut id = [0; 20];
    let h = &msg.header;
    let mut label = utf16(&h.label);
    let mut correlation = h.correlation;
    let mut body = msg.body.clone();
    let mut extension = msg.extension.clone();
    let mut values = vec![
        (PROPID_M_LABEL, string(&mut label)),
        (PROPID_M_BODY_TYPE, number(h.body_type)),
        (PROPID_M_APPSPECIFIC, number(h.app_specific)),
        (PROPID_M_MSGID, bytes(&mut id)),
        (PROPID_M_CORRELATIONID, bytes(&mut correlation)),
        (PROPID_M_PRIORITY, byte(h.priority)),
        (PROPID_M_DELIVERY, byte(h.delivery)),
    ];
    if !body.is_empty() {
        values.push((PROPID_M_BODY, bytes(&mut body)))
    }
    if !extension.is_empty() {
        values.push((PROPID_M_EXTENSION, bytes(&mut extension)))
    }
    let mut f = Props::new(values);
    unsafe { MQSendMessage(q.0, &f.msg(), tx.and_then(|t| t.0.as_ref()))? }
    f.check()?;
    Ok(id)
}

// Thread-affine guard. All queue and transaction handles drop before COM exits.
pub struct Apartment(std::marker::PhantomData<std::rc::Rc<()>>);
impl Apartment {
    pub fn enter() -> Result<Self> {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? }
        Ok(Self(std::marker::PhantomData))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Com::CoUninitialize() }
    }
}

use windows::Win32::{
    Foundation::{HLOCAL, LocalFree},
    Security::{
        Authorization::{
            ConvertSecurityDescriptorToStringSecurityDescriptorW,
            ConvertStringSecurityDescriptorToSecurityDescriptorW,
        },
        DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    },
};

struct LocalBlock(HLOCAL);
impl Drop for LocalBlock {
    fn drop(&mut self) {
        unsafe {
            let _ = LocalFree(Some(self.0));
        }
    }
}
pub fn account_sid(host: &str, account: &str) -> Result<String> {
    use windows::Win32::Security::{
        Authorization::ConvertSidToStringSidW, LookupAccountNameW, PSID, SID_NAME_USE,
    };
    let computer = wide(host)?;
    let target = if host == "." {
        PCWSTR::null()
    } else {
        PCWSTR(computer.as_ptr())
    };
    // SID_MAX_SUB_AUTHORITIES is 15. Windows SECURITY_MAX_SID_SIZE is 68 bytes.
    let mut storage = [0u32; 17];
    let mut bytes = std::mem::size_of_val(&storage) as u32;
    let mut domain = [0u16; 512];
    let mut chars = domain.len() as u32;
    let mut kind = SID_NAME_USE::default();
    let sid = PSID(storage.as_mut_ptr().cast());
    let mut text = PWSTR::null();
    unsafe {
        LookupAccountNameW(
            target,
            &wide(account)?,
            Some(sid),
            &mut bytes,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut chars,
            &mut kind,
        )?;
        ConvertSidToStringSidW(sid, &mut text)?;
        let _owned = LocalBlock(HLOCAL(text.0.cast()));
        text.to_string().map_err(|_| Error::Invalid("Invalid SID"))
    }
}
pub fn permissions(format: &str) -> Result<String> {
    let name = wide(format)?;
    let mut len = 0;
    let mut storage = vec![0u64; 8192];
    let descriptor = PSECURITY_DESCRIPTOR(storage.as_mut_ptr().cast());
    // Keep the aligned descriptor alive until the SDDL conversion completes.
    unsafe {
        MQGetQueueSecurity(
            &name,
            DACL_SECURITY_INFORMATION.0,
            descriptor,
            (storage.len() * 8) as u32,
            &mut len,
        )?;
        let mut text = PWSTR::null();
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            None,
        )?;
        let _owned = LocalBlock(HLOCAL(text.0.cast()));
        text.to_string()
            .map_err(|_| Error::Invalid("SDDL tidak valid"))
    }
}
pub fn change_permissions(format: &str, dacl: &str) -> Result<()> {
    if !dacl.starts_with("D:")
        || !dacl.contains('(')
        || dacl.contains("NO_ACCESS_CONTROL")
        || dacl.len() > 64000
    {
        return Err(Error::Invalid("DACL kosong atau tidak valid"));
    }
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &wide(dacl)?,
            1,
            &mut descriptor,
            None,
        )?;
        let _owned = LocalBlock(HLOCAL(descriptor.0));
        MQSetQueueSecurity(&wide(format)?, DACL_SECURITY_INFORMATION, Some(descriptor))?;
    }
    Ok(())
}

/// Move a completed file into place without replacing a concurrent save.
pub fn publish_backup(from: &std::path::Path, to: &std::path::Path) -> Result<()> {
    use windows::Win32::Storage::FileSystem::MoveFileW;
    let source = HSTRING::from(from.as_os_str());
    let target = HSTRING::from(to.as_os_str());
    unsafe {
        MoveFileW(&source, &target)?;
    }
    Ok(())
}

pub fn computer_dns_name() -> Result<String> {
    use windows::Win32::System::SystemInformation::{
        ComputerNameDnsFullyQualified, GetComputerNameExW,
    };
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    unsafe {
        GetComputerNameExW(
            ComputerNameDnsFullyQualified,
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
        )?;
    }
    decode(&buf)
}

/// PROPID_Q_INSTANCE is public-only. Local private queues have a private
/// format name in a domain but only a direct (reusable) path in a workgroup.
/// Do not issue a review during the creation second of a reusable pathname.
pub fn private_instance(format: &str) -> Result<String> {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    for _ in 0..2 {
        let mut props = Props::new([(PROPID_Q_CREATE_TIME, null())]);
        unsafe {
            MQGetQueueProperties(&wide(format)?, &mut props.queue())?;
        }
        props.check()?;
        let created = unsafe { props.get(PROPID_Q_CREATE_TIME, VT_I4)?.lVal } as u32;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Invalid("Invalid owner clock"))?;
        if created > 0 && u64::from(created) < now.as_secs() {
            return Ok(format!(
                "{} · created {}",
                format.to_ascii_uppercase(),
                created
            ));
        }
        if u64::from(created) != now.as_secs() {
            break;
        }
        std::thread::sleep(Duration::from_millis(1010 - u64::from(now.subsec_millis())));
    }
    Err(Error::Invalid(
        "Cannot verify private queue creation time. Check the host clock and read again.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_list_does_not_take_ownership_of_rust_buffers() {
        assert!(!std::mem::needs_drop::<Value>());
        let mut label = utf16("label");
        let mut body = [1, 2, 3];
        let mut f = Props::new([
            (PROPID_M_LABEL, string(&mut label)),
            (PROPID_M_BODY, bytes(&mut body)),
        ]);
        assert!(f.allocated.is_empty());
        assert_eq!(f.msg().cProp, 2);
        assert_eq!(f.text(PROPID_M_LABEL).unwrap(), "label");
        drop(f);
        assert_eq!(label, utf16("label"));
        assert_eq!(body, [1, 2, 3]);
    }
}
